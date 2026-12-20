#include <QFileInfo>
#include <QGuiApplication>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QNetworkAccessManager>
#include <QNetworkReply>
#include <QProcess>
#include <QQmlApplicationEngine>
#include <QQmlComponent>
#include <QQmlContext>
#include <QTimer>
#include <unistd.h>

class Bridge : public QObject {
  Q_OBJECT
  QProcess task, server;
  QNetworkAccessManager http;
  QString action;
  bool ownsServer = false;
  QByteArray errors;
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
                          QString::fromUtf8(code == 0 ? output : error));
            });
    connect(&task, &QProcess::errorOccurred, this, [this](auto e) {
      if (e == QProcess::FailedToStart)
        emit result(action, false, task.errorString());
    });
    connect(&server, &QProcess::readyReadStandardError, this, [this] {
      const auto lines = server.readAllStandardError().trimmed().split('\n');
      if (!lines.isEmpty())
        emit serverLog(QString::fromUtf8(lines.last().left(300)));
    });
    connect(&server, &QProcess::started, this, [this] {
      ownsServer = true;
      emit hosting(true);
    });
    connect(&server, &QProcess::finished, this,
            [this](int, QProcess::ExitStatus) {
              ownsServer = false;
              emit hosting(false);
            });
    connect(&server, &QProcess::errorOccurred, this,
            [this](auto) { emit serverLog(server.errorString()); });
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
  Q_INVOKABLE void host(bool start, int port) {
    if (start && server.state() == QProcess::NotRunning)
      server.start(cli(), {"serve", "--port", QString::number(port)});
    else if (!start && ownsServer)
      server.terminate();
  }
  Q_INVOKABLE void request(QString base, QString token, QString endpoint,
                           QString prompt) {
    QUrl url(base.trimmed());
    const bool local = url.host() == "127.0.0.1" || url.host() == "::1";
    if (!url.isValid() || url.host().isEmpty() || !url.userInfo().isEmpty() ||
        (url.scheme() != "https" && !(local && url.scheme() == "http")) ||
        (!local && token.isEmpty())) {
      emit reply(endpoint, false,
                 "Adresse invalide. À distance, utiliser HTTPS et un jeton.");
      return;
    }
    url.setPath(endpoint);
    url.setQuery(QString());
    url.setFragment(QString());
    QNetworkRequest req(url);
    req.setAttribute(QNetworkRequest::RedirectPolicyAttribute,
                     QNetworkRequest::ManualRedirectPolicy);
    req.setTransferTimeout(600000);
    if (!token.isEmpty())
      req.setRawHeader("Authorization", "Bearer " + token.toUtf8());
    QNetworkReply *r;
    if (endpoint == "/v1/chat/completions") {
      req.setHeader(QNetworkRequest::ContentTypeHeader, "application/json");
      QJsonObject msg{{"role", "user"}, {"content", prompt}};
      QJsonObject body{{"model", "shinka"}, {"messages", QJsonArray{msg}}};
      r = http.post(req, QJsonDocument(body).toJson(QJsonDocument::Compact));
    } else
      r = http.get(req);
    connect(r, &QNetworkReply::finished, this, [this, r, endpoint] {
      bool ok = r->error() == QNetworkReply::NoError;
      emit reply(endpoint, ok,
                 ok ? QString::fromUtf8(r->readAll()) : r->errorString());
      r->deleteLater();
    });
  }
signals:
  void progress(QString data);
  void result(QString action, bool ok, QString data);
  void hosting(bool running);
  void serverLog(QString info);
  void reply(QString endpoint, bool ok, QString data);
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
  QQmlApplicationEngine engine;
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
