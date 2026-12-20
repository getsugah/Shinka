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
  QProcess task, server;
  Discussions saved;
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
      if (choice["finish_reason"].isString())
        finish = choice["finish_reason"].toString();
    }
    if (!text.isEmpty() || !thought.isEmpty())
      emit chatText(text, thought);
  }
  static QString cli() {
    return QCoreApplication::applicationDirPath() + "/shinka";
  }

public:
  Bridge() {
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
  Q_INVOKABLE void chat(QString base, QString token, QString messages,
                        int limit) {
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
    const QJsonObject body{
        {"model", "shinka"},
        {"messages", QJsonDocument::fromJson(messages.toUtf8()).array()},
        {"max_tokens", limit},
        {"stream", true}};
    pending.clear();
    finish.clear();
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
      const auto error = status == 400 ? "La discussion est trop longue pour ce "
                                         "modèle. Commencez-en une nouvelle."
                                       : r->errorString();
      r->deleteLater();
      stream = nullptr;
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
    return saved.save(id, title, model, messages);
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
};

int main(int argc, char **argv) {
  if (geteuid() == 0) {
    qCritical("Lancer Shinka sans privilèges root.");
    return 1;
  }
  QGuiApplication app(argc, argv);
  app.setApplicationName("Shinka");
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
