#pragma once

#include <QFileSystemWatcher>
#include <QJsonArray>
#include <QJsonObject>
#include <QNetworkAccessManager>
#include <QPointer>
#include <QProcess>
#include <QQuickTextDocument>
#include <QSettings>

#include "discussions.h"
#include "localweb.h"
#include "resident_ui.h"
#include "tool_access.h"

class Bridge : public QObject {
  Q_OBJECT
  Q_PROPERTY(bool dark READ dark NOTIFY darkChanged)
  Q_PROPERTY(bool internet READ internet WRITE setInternet NOTIFY internetChanged)
  Q_PROPERTY(QVariantMap browserState MEMBER browserState)
  Q_PROPERTY(bool browserBusy READ browserBusy NOTIFY browserBusyChanged)
  Q_PROPERTY(QVariantMap shiko READ shiko NOTIFY shikoChanged)
  QVariantMap browserState;
  LocalWeb localWeb;
  struct BrowserChat {
    QHttpServerResponder reply;
    QString id, title, model, folder, text, thought;
    int access=0;
    QJsonArray history;
    QJsonObject stats;
  };
  std::unique_ptr<BrowserChat> browser;
  bool browserBusy() const;
  QProcess task, server;
  ResidentUi resident{[this]{emit shikoChanged();}};
  QVariant principalSpeed;
  Discussions saved;
  ToolAccess tools{[this]{return internet();}, [this](QVariantMap answer){emit toolDone(answer);}};
  QJsonArray calls;      // appels d'outils reçus dans la réponse en cours
  QJsonObject timings;   // derniers compteurs du moteur pour la réponse en cours
  QString identity;      // consigne d'identité d'Instructions.js, « {day} » remplacé par la date
  QNetworkAccessManager http;
  QNetworkAccessManager yumeHttp;
  QNetworkAccessManager browserHttp;
  QString action;
  bool ownsServer = false;
  QString serverError;
  QByteArray serverPending;
  void readServerLog(bool ended);
  QByteArray errors;
  QPointer<QNetworkReply> stream;
  QPointer<QNetworkReply> yumeReply;
  QByteArray pending;
  QString finish;
  QString streamError;
  bool streamEnded = false;
  bool stopped = false;
  QFileSystemWatcher watcher;
  // Thème partagé de Sora : ~/.config/sora/theme.conf, [Theme] dark=true|false.
  static QString themeDir();
  static QString message(const QByteArray &raw);
  // Vide si l'adresse est utilisable : HTTPS et jeton obligatoires hors de cette machine.
  static QString check(const QUrl &url, const QString &token);
  static QNetworkRequest prepare(QUrl url, const QString &token,
                                 const QString &endpoint);
  // Événements du flux : une ligne « data: {…} » par fragment de réponse.
  void consume();
  static QByteArray lineJson(const QJsonObject &o);
  static QString jsonText(const QJsonArray &a);
  void browserDone(bool ok,const QString &why);
  bool browserBlocked() const;
  void browserGenerate(const QJsonObject &v,QHttpServerResponder &&r);
  void browserApi(const QHttpServerRequest &req,QHttpServerResponder &&r);
  static QString cli();

public:
  Bridge();
  static QSettings settings();
  bool internet() const;
  void setInternet(bool on);
  bool dark() const;
  ~Bridge() override;
  Q_INVOKABLE int threads();
  QVariantMap shiko() const;
  Q_INVOKABLE bool startShiko(QString path,int threads,int context,int batch,QString cache);
  Q_INVOKABLE void stopShiko();
  Q_INVOKABLE void cancelShikoTest();
  Q_INVOKABLE bool testShiko(QString prompt);
  Q_INVOKABLE QVariantMap shikoResources();
  Q_INVOKABLE QVariantMap startBrowser(QString address,int port);
  Q_INVOKABLE QString browserQr(QString address);
  Q_INVOKABLE void stopBrowser();
  Q_INVOKABLE int utf8Bytes(QString text);
  Q_INVOKABLE QString localPath(QUrl url);
  Q_INVOKABLE void execute(QString name, QStringList args);
  Q_INVOKABLE void cancel();
  // profile 0 : celui déjà actif.
  Q_INVOKABLE void host(bool start, int port, int profile, int context, QStringList extra = {});
  Q_INVOKABLE void request(QString base, QString token, QString endpoint);
  // messages : conversation entière, la réponse arrive par chatText puis chatDone.
  // tools : proposer au modèle les fichiers et Internet, selon les droits donnés.
  Q_INVOKABLE void chat(QString base, QString token, QString messages,
                        int limit, bool tools, QVariantMap options);
  Q_INVOKABLE void stopChat();
  // Mémoire occupée en ce moment, en octets. Carte : celle qui a le plus de mémoire.
  Q_INVOKABLE QVariantMap resources();
  static QList<qint64> children(qint64 pid);
  // Octets d'un processus sur la carte, puis en mémoire.
  static std::pair<double, double> footprint(qint64 pid);
  Q_INVOKABLE QString setting(QString key, QString fallback) { return settings().value(key, fallback).toString(); }
  Q_INVOKABLE void setSetting(QString key, QString value) { settings().setValue(key, value); }
  Q_INVOKABLE void setIdentity(QString text) { identity = text; }
  Q_INVOKABLE QVariantList discussions(QString query);
  Q_INVOKABLE void stopYume();
  Q_INVOKABLE bool inferYume(QString policy, QString passage, int limit);
  // Canal privé vers le cœur. Aucune opération mémoire dans les outils du LLM.
  Q_INVOKABLE QVariantMap memory(QVariantMap request);
  // Les grandes archives utilisent un processus asynchrone dédié.
  Q_INVOKABLE void transferMemory(bool importing, QString path);
  Q_INVOKABLE QVariantMap discussion(QString id);
  Q_INVOKABLE QString saveDiscussion(QString id, QString title, QString model,
                                     QString messages, int toolBudget);
  // Droits de la discussion ouverte. Vide si le dossier est accepté.
  Q_INVOKABLE QString openFolder(QString path, int level);
  Q_INVOKABLE void setAccess(int level);
  Q_INVOKABLE QString folder();
  Q_INVOKABLE int access();
  QJsonArray available() const;
  Q_INVOKABLE bool hasTools();
  // Adresses que le modèle peut ouvrir, et fichiers déjà lus dans la discussion.
  Q_INVOKABLE void resetTools(bool read);
  Q_INVOKABLE void resetRead();
  Q_INVOKABLE void allowLinks(QString text);
  // La réponse arrive par toolDone : résultat, ou accord à demander (ask).
  Q_INVOKABLE void runTool(QString name, QString arguments, int limit);
  Q_INVOKABLE void approveTool();
  Q_INVOKABLE void stopTool();
  Q_INVOKABLE QString undoWrite(QString data);
  Q_INVOKABLE bool deleteDiscussion(QString id);
  // Espace entre les paragraphes d'une réponse, absent du Markdown de Qt.
  Q_INVOKABLE void airy(QQuickTextDocument *quick);
  Q_INVOKABLE void openLink(QUrl url);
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
  void memoryTransferred(QString error);
  void yumeResult(QString error, QString output, QVariantMap usage);
  void shikoChanged();
  void browserBusyChanged();
  void browserHistoryChanged(QString id,bool deleted);
  void browserModelRequested(int profile);
};
