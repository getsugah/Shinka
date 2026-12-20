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
#include <QProcess>
#include <QQmlApplicationEngine>
#include <QQmlComponent>
#include <QQmlContext>
#include <QQmlNetworkAccessManagerFactory>
#include <QSettings>
#include <QStandardPaths>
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
      const auto choice = QJsonDocument::fromJson(line.mid(5).trimmed())
                              .object()["choices"]
                              .toArray()
                              .at(0)
                              .toObject();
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
  Q_INVOKABLE void host(bool start, int port, int profile) {
    QStringList args{"serve", "--port", QString::number(port)};
    if (profile > 0)
      args << "--profile" << QString::number(profile) << "--activate";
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
                        int limit, bool tools) {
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
        {"stream", true}};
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
