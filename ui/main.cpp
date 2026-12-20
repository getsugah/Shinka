#include <QDesktopServices>
#include <QDir>
#include <QFileInfo>
#include <QFileSystemWatcher>
#include <QGuiApplication>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QNetworkAccessManager>
#include <QNetworkReply>
#include <QPalette>
#include <QPointer>
#include <QHash>
#include <QProcess>
#include <QQmlApplicationEngine>
#include <QQmlComponent>
#include <QQmlContext>
#include <QQmlNetworkAccessManagerFactory>
#include <QQuickTextDocument>
#include <QSettings>
#include <QStandardPaths>
#include <QThread>
#include <QTextBlock>
#include <QTextCursor>
#include <QTextDocument>
#include <QTextList>
#include <QTimer>
#include <unistd.h>

#include "discussions.h"
#include "files.h"
#include "web.h"

// Les réponses d'un modèle sont affichées en Markdown : aucune image ne doit être chargée.
class Offline : public QNetworkAccessManager {
public:
  using QNetworkAccessManager::QNetworkAccessManager;

protected:
  QNetworkReply *createRequest(Operation op, const QNetworkRequest &,
                               QIODevice *data) override {
    return QNetworkAccessManager::createRequest(
        op, QNetworkRequest(QUrl("blocked:")), data);
  }
};
struct OfflineFactory : QQmlNetworkAccessManagerFactory {
  QNetworkAccessManager *create(QObject *parent) override {
    return new Offline(parent);
  }
};

class Bridge : public QObject {
  Q_OBJECT
  Q_PROPERTY(bool dark READ dark NOTIFY darkChanged)
  Q_PROPERTY(bool internet READ internet WRITE setInternet NOTIFY internetChanged)
  QProcess task, server;
  Discussions saved;
  Files files;
  Web web;
  QJsonArray calls;      // appels d'outils reçus dans la réponse en cours
  QJsonObject waiting;   // recherche en attente d'accord
  bool filesRead = false; // un fichier a été lu dans cette discussion
  QNetworkAccessManager http;
  QString action;
  bool ownsServer = false;
  QString serverError;
  QByteArray errors;
  QPointer<QNetworkReply> stream;
  QByteArray pending;
  QString finish;
  bool stopped = false;
  QFileSystemWatcher watcher;
  // Thème partagé de Sora : ~/.config/sora/theme.conf, [Theme] dark=true|false.
  static QString themeDir() {
    return QStandardPaths::writableLocation(
               QStandardPaths::GenericConfigLocation) +
           "/sora";
  }
  static QString message(const QByteArray &raw) {
    for (const auto &line : raw.split('\n')) {
      const auto error = QJsonDocument::fromJson(line).object()["error"];
      if (error.isString())
        return error.toString();
    }
    return QString::fromUtf8(raw.trimmed());
  }
  // Vide si l'adresse est utilisable : HTTPS et jeton obligatoires hors de cette machine.
  static QString check(const QUrl &url, const QString &token) {
    const bool local = url.host() == "127.0.0.1" || url.host() == "::1";
    if (!url.isValid() || url.host().isEmpty() || !url.userInfo().isEmpty() ||
        (url.scheme() != "https" && !(local && url.scheme() == "http")) ||
        (!local && token.isEmpty()))
      return "Adresse invalide. À distance, il faut une adresse HTTPS et un "
             "jeton.";
    return {};
  }
  static QNetworkRequest prepare(QUrl url, const QString &token,
                                 const QString &endpoint) {
    url.setPath(endpoint);
    url.setQuery(QString());
    url.setFragment(QString());
    QNetworkRequest req(url);
    req.setAttribute(QNetworkRequest::RedirectPolicyAttribute,
                     QNetworkRequest::ManualRedirectPolicy);
    if (!token.isEmpty())
      req.setRawHeader("Authorization", "Bearer " + token.toUtf8());
    return req;
  }
  // Événements du flux : une ligne « data: {…} » par fragment de réponse.
  void consume() {
    QString text, thought;
    for (qsizetype end; (end = pending.indexOf('\n')) >= 0;) {
      const auto line = pending.left(end).trimmed();
      pending.remove(0, end + 1);
      if (!line.startsWith("data:"))
        continue;
      const auto event = QJsonDocument::fromJson(line.mid(5).trimmed()).object();
      if (const auto t = event["timings"].toObject(); !t.isEmpty())
        emit chatStats(t["predicted_per_second"].toDouble(), t["predicted_n"].toInt(), t["prompt_per_second"].toDouble(),
                       t["cache_n"].toInt() + t["prompt_n"].toInt() + t["predicted_n"].toInt());
      const auto choice = event["choices"].toArray().at(0).toObject();
      const auto delta = choice["delta"].toObject();
      text += delta["content"].toString();
      thought += delta["reasoning_content"].toString();
      for (const auto &part : delta["tool_calls"].toArray()) {
        const auto piece = part.toObject();
        const int i = piece["index"].toInt();
        if (i < 0 || i > 31)
          continue;
        while (calls.size() <= i)
          calls << QJsonObject{{"type", "function"}, {"id", ""}, {"function", QJsonObject{{"name", ""}, {"arguments", ""}}}};
        auto call = calls[i].toObject();
        auto fn = call["function"].toObject();
        const auto more = piece["function"].toObject();
        fn["name"] = fn["name"].toString() + more["name"].toString();
        fn["arguments"] = fn["arguments"].toString() + more["arguments"].toString();
        call["id"] = call["id"].toString() + piece["id"].toString();
        call["function"] = fn;
        calls[i] = call;
      }
      if (choice["finish_reason"].isString())
        finish = choice["finish_reason"].toString();
    }
    if (!text.isEmpty() || !thought.isEmpty())
      emit chatText(text, thought);
  }
  static QVariantMap failure(const QString &why) {
    return {{"result", "Erreur : " + why}, {"label", "Action refusée : " + why}, {"data", QVariantMap()}};
  }
  static QString cli() {
    return QCoreApplication::applicationDirPath() + "/shinka";
  }

public:
  Bridge() {
    connect(&web, &Web::done, this, &Bridge::toolDone);
    connect(&task, &QProcess::readyReadStandardError, this, [this] {
      while (task.canReadLine()) {
        const auto line = task.readLine();
        const auto obj = QJsonDocument::fromJson(line).object();
        if (obj.contains("stage"))
          emit progress(QString::fromUtf8(line));
        else
          errors += line;
      }
    });
    task.setReadChannel(QProcess::StandardError);
    connect(&task, &QProcess::finished, this,
            [this](int code, QProcess::ExitStatus status) {
              const auto output = task.readAllStandardOutput();
              const auto error = errors + task.readAllStandardError();
              emit result(action, code == 0 && status == QProcess::NormalExit,
                          code == 0 ? QString::fromUtf8(output) : message(error));
            });
    connect(&task, &QProcess::errorOccurred, this, [this](auto e) {
      if (e == QProcess::FailedToStart)
        emit result(action, false, task.errorString());
    });
    connect(&server, &QProcess::readyReadStandardError, this, [this] {
      const auto lines = server.readAllStandardError().trimmed().split('\n');
      for (const auto &line : lines)
        if (const auto error = QJsonDocument::fromJson(line).object()["error"];
            error.isString())
          serverError = error.toString();
      emit serverLog(QString::fromUtf8(lines.last().left(300)));
    });
    connect(&server, &QProcess::started, this, [this] {
      ownsServer = true;
      serverError.clear();
      emit hosting(true, {});
    });
    connect(&server, &QProcess::finished, this,
            [this](int, QProcess::ExitStatus) {
              ownsServer = false;
              emit hosting(false, serverError);
            });
    connect(&server, &QProcess::errorOccurred, this,
            [this](auto e) {
              if (e == QProcess::FailedToStart)
                emit hosting(false, server.errorString());
            });
    QDir().mkpath(themeDir());
    watcher.addPath(themeDir());
    connect(&watcher, &QFileSystemWatcher::directoryChanged, this,
            &Bridge::darkChanged);
  }
  static QSettings settings() {
    return QSettings(QStandardPaths::writableLocation(QStandardPaths::GenericConfigLocation) + "/shinka/shinka.conf", QSettings::IniFormat);
  }
  bool internet() const { return settings().value("Chat/internet", false).toBool(); }
  void setInternet(bool on) {
    if (on == internet())
      return;
    settings().setValue("Chat/internet", on);
    emit internetChanged();
  }
  bool dark() const {
    return QSettings(themeDir() + "/theme.conf", QSettings::IniFormat)
        .value("Theme/dark", true)
        .toBool();
  }
  ~Bridge() override {
    for (auto p : {&task, &server})
      if (p->state() != QProcess::NotRunning) {
        p->terminate();
        if (!p->waitForFinished(3000)) {
          p->kill();
          p->waitForFinished();
        }
      }
  }
  Q_INVOKABLE int threads() { return QThread::idealThreadCount(); }
  Q_INVOKABLE QString localPath(QUrl url) { return url.toLocalFile(); }
  Q_INVOKABLE void execute(QString name, QStringList args) {
    if (task.state() != QProcess::NotRunning) {
      emit result(name, false, "Une opération est déjà en cours.");
      return;
    }
    errors.clear();
    action = name;
    task.start(cli(), args);
  }
  Q_INVOKABLE void cancel() {
    if (task.state() == QProcess::Running)
      task.terminate();
  }
  // profile 0 : celui déjà actif.
  Q_INVOKABLE void host(bool start, int port, int profile, int context, QStringList extra = {}) {
    QStringList args{"serve", "--port", QString::number(port)};
    if (profile > 0)
      args << "--profile" << QString::number(profile) << "--activate";
    if (context > 0)
      args << "--context" << QString::number(context);
    args << extra;
    if (start && server.state() == QProcess::NotRunning)
      server.start(cli(), args);
    else if (!start && ownsServer)
      server.terminate();
  }
  Q_INVOKABLE void request(QString base, QString token, QString endpoint) {
    const QUrl url(base.trimmed());
    if (const auto error = check(url, token); !error.isEmpty()) {
      emit reply(endpoint, false, error);
      return;
    }
    auto req = prepare(url, token, endpoint);
    req.setTransferTimeout(10000);
    auto *r = http.get(req);
    connect(r, &QNetworkReply::finished, this, [this, r, endpoint] {
      const bool ok = r->error() == QNetworkReply::NoError;
      emit reply(endpoint, ok,
                 ok ? QString::fromUtf8(r->readAll()) : r->errorString());
      r->deleteLater();
    });
  }
  // messages : conversation entière, la réponse arrive par chatText puis chatDone.
  // tools : proposer au modèle les fichiers et Internet, selon les droits donnés.
  Q_INVOKABLE void chat(QString base, QString token, QString messages,
                        int limit, bool tools, QVariantMap options) {
    const QUrl url(base.trimmed());
    if (const auto error = check(url, token); !error.isEmpty()) {
      emit chatDone(false, error);
      return;
    }
    if (stream)
      return;
    auto req = prepare(url, token, "/v1/chat/completions");
    req.setTransferTimeout(600000);
    req.setHeader(QNetworkRequest::ContentTypeHeader, "application/json");
    QJsonObject body{
        {"model", "shinka"},
        {"messages", QJsonDocument::fromJson(messages.toUtf8()).array()},
        {"max_tokens", limit},
        {"stream", true},
        {"timings_per_token", true}};
    for (auto it = options.cbegin(); it != options.cend(); ++it)
      body[it.key()] = QJsonValue::fromVariant(it.value());
    if (const auto list = available(); tools && !list.isEmpty())
      body["tools"] = list;
    pending.clear();
    finish.clear();
    calls = {};
    stopped = false;
    stream = http.post(req, QJsonDocument(body).toJson(QJsonDocument::Compact));
    auto *r = stream.data();
    connect(r, &QNetworkReply::readyRead, this, [this, r] {
      if (r->error() == QNetworkReply::NoError) {
        pending += r->readAll();
        consume();
      }
    });
    connect(r, &QNetworkReply::finished, this, [this, r] {
      const auto status =
          r->attribute(QNetworkRequest::HttpStatusCodeAttribute).toInt();
      const bool ok = r->error() == QNetworkReply::NoError;
      if (ok) {
        pending += r->readAll() + '\n';
        consume();
      }
      auto error = r->errorString();
      if (status == 400) {
        const auto info = QJsonDocument::fromJson(r->readAll()).object()["error"].toObject();
        error = info.isEmpty() || info["type"].toString().contains("context")
                    ? "La discussion est trop longue pour ce modèle. Commencez-en une nouvelle."
                    : "Demande refusée par le modèle : " + info["message"].toString().left(300);
      }
      r->deleteLater();
      stream = nullptr;
      if (ok && !stopped && finish == "tool_calls" && !calls.isEmpty()) {
        emit chatTools(QJsonDocument(calls).toJson(QJsonDocument::Compact));
        return;
      }
      emit chatDone(ok || stopped, stopped ? "stop" : ok ? finish : error);
    });
  }
  Q_INVOKABLE void stopChat() {
    if (stream) {
      stopped = true;
      stream->abort();
    }
  }
  // Mémoire occupée en ce moment, en octets. Carte : celle qui a le plus de mémoire.
  Q_INVOKABLE QVariantMap resources() {
    const auto number = [](const QString &path) {
      QFile f(path);
      return f.open(QIODevice::ReadOnly) ? f.readAll().trimmed().toDouble() : 0.0;
    };
    QVariantMap out{{"vram", 0.0}, {"vramUsed", 0.0}, {"heat", 0.0}, {"ram", 0.0}, {"ramUsed", 0.0},
                    {"junction", 0.0}, {"memory", 0.0}, {"modelVram", 0.0}, {"modelRam", 0.0}};
    for (const auto &card : QDir("/sys/class/drm").entryList({"card?", "card??"}, QDir::Dirs)) {
      const QString dir = "/sys/class/drm/" + card + "/device/";
      const auto total = number(dir + "mem_info_vram_total");
      if (total <= out["vram"].toDouble())
        continue;
      out["vram"] = total;
      out["vramUsed"] = number(dir + "mem_info_vram_used");
      for (const char *key : {"heat", "junction", "memory"})
        out[key] = 0.0;
      for (const auto &sensor : QDir(dir + "hwmon").entryList(QDir::Dirs | QDir::NoDotAndDotDot))
        for (int i = 1; i <= 3; ++i) {
          const QString temp = dir + "hwmon/" + sensor + "/temp" + QString::number(i);
          QFile label(temp + "_label");
          const auto name = label.open(QIODevice::ReadOnly) ? label.readAll().trimmed() : QByteArray();
          const char *key = name == "junction" ? "junction" : name == "mem" ? "memory" : i == 1 ? "heat" : nullptr;
          if (key)
            out[key] = number(temp + "_input") / 1000;
        }
    }
    QFile f("/proc/meminfo");
    double total = 0, free = 0;
    if (f.open(QIODevice::ReadOnly))
      for (const auto &line : f.readAll().split('\n')) {
        const auto value = line.mid(line.indexOf(':') + 1).simplified().split(' ').value(0).toDouble() * 1024;
        if (line.startsWith("MemTotal:"))
          total = value;
        else if (line.startsWith("MemAvailable:"))
          free = value;
      }
    out["ram"] = total;
    out["ramUsed"] = total - free;
    // Le moteur est un enfant du serveur : lui seul porte le modèle.
    if (server.state() == QProcess::Running)
      for (const auto pid : children(server.processId())) {
        const auto [vram, ram] = footprint(pid);
        out["modelVram"] = out["modelVram"].toDouble() + vram;
        out["modelRam"] = out["modelRam"].toDouble() + ram;
      }
    return out;
  }
  static QList<qint64> children(qint64 pid) {
    QList<qint64> out;
    const QString tasks = "/proc/" + QString::number(pid) + "/task/";
    for (const auto &thread : QDir(tasks).entryList(QDir::Dirs | QDir::NoDotAndDotDot)) {
      QFile f(tasks + thread + "/children");
      if (f.open(QIODevice::ReadOnly))
        for (const auto &child : f.readAll().simplified().split(' '))
          if (!child.isEmpty())
            out << child.toLongLong();
    }
    return out;
  }
  // Octets d'un processus sur la carte, puis en mémoire.
  static std::pair<double, double> footprint(qint64 pid) {
    const QString dir = "/proc/" + QString::number(pid) + "/";
    const auto field = [](const QByteArray &text, const QByteArray &name) {
      for (const auto &line : text.split('\n'))
        if (line.startsWith(name)) {
          const auto words = line.mid(name.size()).simplified().split(' ');
          const auto unit = words.value(1);
          return words.value(0).toDouble() * (unit == "MiB" ? 1048576 : unit.isEmpty() ? 1 : 1024);
        }
      return 0.0;
    };
    const auto read = [](const QString &path) {
      QFile f(path);
      return f.open(QIODevice::ReadOnly) ? f.readAll() : QByteArray();
    };
    // Un même client peut être ouvert par plusieurs descripteurs.
    QHash<QByteArray, double> clients;
    for (const auto &fd : QDir(dir + "fdinfo").entryList(QDir::Files)) {
      const auto text = read(dir + "fdinfo/" + fd);
      const auto at = text.indexOf("drm-client-id:");
      if (at >= 0)
        clients[text.mid(at, text.indexOf('\n', at) - at)] = field(text, "drm-memory-vram:");
    }
    double vram = 0;
    for (const auto bytes : clients)
      vram += bytes;
    return {vram, field(read(dir + "status"), "VmRSS:")};
  }
  Q_INVOKABLE QString setting(QString key, QString fallback) { return settings().value(key, fallback).toString(); }
  Q_INVOKABLE void setSetting(QString key, QString value) { settings().setValue(key, value); }
  Q_INVOKABLE QVariantList discussions(QString query) { return saved.list(query); }
  Q_INVOKABLE QVariantMap discussion(QString id) { return saved.load(id); }
  Q_INVOKABLE QString saveDiscussion(QString id, QString title, QString model,
                                     QString messages) {
    return saved.save(id, title, model, messages, files.path(), files.access());
  }
  // Droits de la discussion ouverte. Vide si le dossier est accepté.
  Q_INVOKABLE QString openFolder(QString path, int level) { return files.open(path, level); }
  Q_INVOKABLE void setAccess(int level) { files.setLevel(level); }
  Q_INVOKABLE QString folder() { return files.path(); }
  Q_INVOKABLE int access() { return files.access(); }
  QJsonArray available() const {
    auto list = files.tools();
    if (internet())
      for (const auto &tool : Web::tools())
        list << tool;
    return list;
  }
  Q_INVOKABLE bool hasTools() { return !available().isEmpty(); }
  // Adresses que le modèle peut ouvrir, et fichiers déjà lus dans la discussion.
  Q_INVOKABLE void resetTools(bool read) {
    stopTool();
    web.forget();
    filesRead = read;
  }
  Q_INVOKABLE void resetRead() { filesRead = true; }
  Q_INVOKABLE void allowLinks(QString text) { web.allow(text); }
  // La réponse arrive par toolDone : résultat, ou accord à demander (ask).
  Q_INVOKABLE void runTool(QString name, QString arguments, int limit) {
    const auto doc = QJsonDocument::fromJson(arguments.toUtf8());
    const auto args = doc.object();
    waiting = {};
    if (!doc.isObject())
      emit toolDone(failure("demande du modèle illisible"));
    else if (files.owns(name)) {
      filesRead = filesRead || files.access() != Files::None;
      emit toolDone(files.call(name, args, limit));
    } else if (!Web::owns(name) || !internet())
      emit toolDone(failure("outil non autorisé"));
    else if (filesRead && name == "web_search") {
      waiting = {{"args", args}, {"limit", limit}};
      emit toolDone({{"ask", true},
                     {"title", "Rechercher sur Internet"},
                     {"diff", QVariantList{QVariantMap{{"kind", " "}, {"text", args["query"].toString().simplified().left(200)}}}}});
    } else
      web.call(name, args, limit);
  }
  Q_INVOKABLE void approveTool() {
    if (waiting.isEmpty()) {
      emit toolDone(files.apply());
      return;
    }
    const auto call = std::exchange(waiting, {});
    web.call("web_search", call["args"].toObject(), call["limit"].toInt());
  }
  Q_INVOKABLE void stopTool() {
    waiting = {};
    files.drop();
    web.stop();
  }
  Q_INVOKABLE QString undoWrite(QString data) {
    return Files::undo(QJsonDocument::fromJson(data.toUtf8()).object().toVariantMap());
  }
  Q_INVOKABLE bool deleteDiscussion(QString id) { return saved.remove(id); }
  // Espace entre les paragraphes d'une réponse, absent du Markdown de Qt.
  Q_INVOKABLE void airy(QQuickTextDocument *quick) {
    auto *doc = quick ? quick->textDocument() : nullptr;
    if (!doc)
      return;
    QTextCursor cursor(doc);
    cursor.beginEditBlock();
    for (auto block = doc->begin(); block.isValid(); block = block.next()) {
      auto format = block.blockFormat();
      const bool list = block.textList() && block.next().isValid() && block.next().textList();
      format.setTopMargin(format.headingLevel() && block.blockNumber() ? 8 : 0);
      format.setBottomMargin(!block.next().isValid() ? 0 : list ? 3 : 9);
      format.setLineHeight(118, QTextBlockFormat::ProportionalHeight);
      cursor.setPosition(block.position());
      cursor.setBlockFormat(format);
    }
    cursor.endEditBlock();
  }
  Q_INVOKABLE void openLink(QUrl url) {
    if (url.scheme() == "https" || url.scheme() == "http")
      QDesktopServices::openUrl(url);
  }
signals:
  void progress(QString data);
  void result(QString action, bool ok, QString data);
  void hosting(bool running, QString error);
  void serverLog(QString info);
  void reply(QString endpoint, bool ok, QString data);
  void chatText(QString text, QString thought);
  void chatDone(bool ok, QString reason);
  void darkChanged();
  void internetChanged();
  void chatTools(QString calls);
  // Tokens par seconde, tokens produits, lecture par seconde, contexte occupé.
  void chatStats(double speed, int tokens, double reading, int used);
  void toolDone(QVariantMap answer);
};

int main(int argc, char **argv) {
  if (geteuid() == 0) {
    qCritical("Lancer Shinka sans privilèges root.");
    return 1;
  }
  QGuiApplication app(argc, argv);
  app.setApplicationName("Shinka");
  auto palette = app.palette();
  palette.setColor(QPalette::Link, QColor("#5f9bc9"));  // lisible en clair comme en sombre
  app.setPalette(palette);
  app.setDesktopFileName("org.sora.Shinka");
  const auto dir = QCoreApplication::applicationDirPath() + "/../share/shinka";
  Bridge bridge;
  OfflineFactory offline;
  QQmlApplicationEngine engine;
  engine.setNetworkAccessManagerFactory(&offline);
  engine.addImportPath(dir);
  engine.rootContext()->setContextProperty("bridge", &bridge);
  engine.rootContext()->setContextProperty("checking",
                                           app.arguments().contains("--check"));
  const auto url = QUrl::fromLocalFile(dir + "/Main.qml");
  if (app.arguments().contains("--check")) {
    QQmlComponent component(&engine, url, QQmlComponent::PreferSynchronous);
    if (!component.isReady()) {
      qCritical().noquote() << component.errorString();
      return 1;
    }
    QScopedPointer<QObject> object(component.create());
    if (!object) {
      qCritical().noquote() << component.errorString();
      return 1;
    }
    return 0;
  }
  engine.load(url);
  if (engine.rootObjects().isEmpty())
    return 1;
  return app.exec();
}
#include "main.moc"
