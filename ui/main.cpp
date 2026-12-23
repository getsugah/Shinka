#include "bridge.h"

#include <QGuiApplication>
#include <QNetworkRequest>
#include <QPalette>
#include <QQmlApplicationEngine>
#include <QQmlComponent>
#include <QQmlContext>
#include <QQmlNetworkAccessManagerFactory>
#include <unistd.h>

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
