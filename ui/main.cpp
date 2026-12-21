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
#include <QNetworkProxy>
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
#include <QUrlQuery>
#include <unistd.h>

#include "discussions.h"
#include "files.h"
#include "localweb.h"
#include "resident_ui.h"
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
  bool browserBusy() const { return bool(browser); }
  QProcess task, server;
  ResidentUi resident{[this]{emit shikoChanged();}};
  QVariant principalSpeed;
  Discussions saved;
  Files files;
  Web web;
  QJsonArray calls;      // appels d'outils reçus dans la réponse en cours
  QJsonObject waiting;   // recherche en attente d'accord
  bool filesRead = false; // un fichier a été lu dans cette discussion
  QNetworkAccessManager http;
  QNetworkAccessManager yumeHttp;
  QNetworkAccessManager browserHttp;
  QString action;
  bool ownsServer = false;
  QString serverError;
  QByteArray errors;
  QPointer<QNetworkReply> stream;
  QPointer<QNetworkReply> yumeReply;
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
      if (const auto t = event["timings"].toObject(); !t.isEmpty()) {
        principalSpeed=t["predicted_per_second"].toVariant();
        if (browser) {
          browser->stats={{"tps",t["predicted_per_second"]},{"tokens",t["predicted_n"]},
                          {"used",t["prompt_n"].toInt()+t["predicted_n"].toInt()+t["cache_n"].toInt()}};
          browser->reply.writeChunk(lineJson({{"stats",browser->stats}}));
        } else
        emit chatStats(t["predicted_per_second"].toDouble(), t["predicted_n"].toInt(), t["prompt_per_second"].toDouble(),
                       t["cache_n"].toInt() + t["prompt_n"].toInt() + t["predicted_n"].toInt());
      }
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
    if (browser && (!text.isEmpty() || !thought.isEmpty())) {
      browser->text+=text;
      browser->thought+=thought;
      browser->reply.writeChunk(lineJson({{"text",text},{"thought",thought}}));
      if (browser->text.size()+browser->thought.size()>1024*1024)
        QTimer::singleShot(0,this,[this]{if (browser) stopChat();});
    } else if (!text.isEmpty() || !thought.isEmpty())
      emit chatText(text, thought);
  }
  static QByteArray lineJson(const QJsonObject &o) {
    return QJsonDocument(o).toJson(QJsonDocument::Compact)+'\n';
  }
  static QString jsonText(const QJsonArray &a) {
    return QString::fromUtf8(QJsonDocument(a).toJson(QJsonDocument::Compact));
  }
  void browserDone(bool ok,const QString &why) {
    auto done=std::move(browser);
    if (!done) return;
    QString failure;
    if (!done->text.isEmpty() || !done->thought.isEmpty()) {
      done->history.append(QJsonObject{{"role","assistant"},{"text",done->text},{"thought",done->thought},
        {"extra",QString::fromUtf8(QJsonDocument(done->stats).toJson(QJsonDocument::Compact))}});
      if (saved.save(done->id,done->title,done->model,jsonText(done->history),done->folder,done->access).isEmpty())
        failure="Écriture de la réponse impossible.";
    }
    if (failure.isEmpty() && !ok) failure=why;
    done->reply.writeEndChunked(lineJson({{"done",true},{"error",failure},{"reason",why}}));
    emit browserBusyChanged();
    emit browserHistoryChanged(done->id,false);
  }
  bool browserBlocked() const {
    return stream || yumeReply || browser || browserState.value("busy").toBool() ||
      (!ownsServer && server.state()!=QProcess::NotRunning);
  }
  void browserGenerate(const QJsonObject &v,QHttpServerResponder &&r) {
    using Status=QHttpServerResponder::StatusCode;
    if (browserBlocked()) {LocalWeb::error(r,"Une opération utilise déjà le moteur.",Status::Conflict);return;}
    if (!ownsServer || !browserState.value("ready").toBool()) {
      LocalWeb::error(r,"Chargez un modèle local.",Status::ServiceUnavailable);return;
    }
    const auto text=v["text"].toString().trimmed(), id=v["id"].toString();
    const auto context=browserState.value("context").toInt();
    const int limit=std::clamp(v["tokens"].toInt(512),1,std::max(1,context/2));
    if (text.isEmpty() || text.toUtf8().size()+128>context-limit || id.isEmpty()) {
      LocalWeb::error(r,"Message vide ou trop long pour le contexte.");return;
    }
    const auto disk=QJsonObject::fromVariantMap(saved.load(id));
    if (disk.isEmpty()) {LocalWeb::error(r,"Discussion introuvable.",Status::NotFound);return;}
    auto history=disk["messages"].toArray();
    const auto model=browserState.value("model").toString();
    const auto title=history.isEmpty() ? text.simplified().left(80) : disk["title"].toString();
    const auto folder=disk["folder"].toString();
    const int access=disk["access"].toInt();
    history.append(QJsonObject{{"role","user"},{"text",text},{"thought",""},{"extra",""}});
    if (saved.save(id,title,model,jsonText(history),folder,access).isEmpty()) {
      LocalWeb::error(r,"Écriture impossible.",Status::InternalServerError);return;
    }
    memory({{"op","episode"},{"id",id}});
    QJsonArray messages;
    int room=context-limit-64;
    for (qsizetype i=history.size();i>0;--i) {
      const auto m=history[i-1].toObject();
      const auto role=m["role"].toString(), content=m["text"].toString();
      if (content.isEmpty() || (role!="user" && role!="assistant")) continue;
      room-=content.toUtf8().size()+16;
      if (room<0) break;
      messages.prepend(QJsonObject{{"role",role},{"content",content}});
    }
    while (messages.size()>1 && messages.first().toObject()["role"]!="user") messages.removeFirst();
    QVariantMap options{{"temperature",std::clamp(v["temperature"].toDouble(0.7),0.0,2.0)}};
    const auto reasoning=v["reasoning"].toString();
    if (reasoning=="none" || reasoning=="low") options.insert("reasoning_effort",reasoning);
    if (reasoning=="low") options.insert("thinking_budget_tokens",400);
    browser=std::unique_ptr<BrowserChat>(new BrowserChat{std::move(r),id,title,model,folder,{},{},access,history,{}});
    emit browserBusyChanged();
    LocalWeb::begin(browser->reply);
    browser->reply.writeChunk(lineJson({{"id",id},{"title",title}}));
    chat("http://127.0.0.1:8787",{},jsonText(messages),limit,false,options);
  }
  void browserApi(const QHttpServerRequest &req,QHttpServerResponder &&r) {
    using Status=QHttpServerResponder::StatusCode;
    QUrlQuery query(req.url());
    const auto op=query.queryItemValue("op"),id=query.queryItemValue("id");
    if (req.method()==QHttpServerRequest::Method::Get) {
      if (op=="status") {
        auto state=QJsonObject::fromVariantMap(browserState);
        state["busy"]=browserBlocked();
        state["running"]=bool(browser);
        state["conversation"]=browser ? browser->id : QString();
        state["resources"]=QJsonObject::fromVariantMap(resources());
        LocalWeb::json(r,state);
      } else if (op=="history") {
        LocalWeb::json(r,{{"rows",QJsonArray::fromVariantList(saved.list(query.queryItemValue("query")).mid(0,200))}});
      } else if (op=="discussion") {
        auto obj=QJsonObject::fromVariantMap(saved.load(id));
        if (obj.isEmpty()) {LocalWeb::error(r,"Discussion introuvable.",Status::NotFound);return;}
        obj.remove("folder");obj.remove("access");
        QJsonArray safe;
        for (const auto &m:obj["messages"].toArray()) {
          auto msg=m.toObject();
          auto extra=QJsonDocument::fromJson(msg.take("extra").toString().toUtf8()).object();
          if (msg["role"]=="assistant") msg["tps"]=extra["tps"];
          safe.append(msg);
        }
        obj["messages"]=safe;
        LocalWeb::json(r,obj);
      } else if (op=="memory") {
        const auto result=memory({{"op","list"},{"query",query.queryItemValue("query").left(256)},
          {"offset",std::max(0,query.queryItemValue("offset").toInt())}});
        LocalWeb::json(r,QJsonObject::fromVariantMap(result));
      } else LocalWeb::error(r,"Route inconnue.",Status::NotFound);
      return;
    }
    if (req.value("content-type").split(';').value(0).trimmed()!="application/json") {
      LocalWeb::error(r,"JSON requis.");return;
    }
    const auto doc=QJsonDocument::fromJson(req.body());
    if (!doc.isObject()) {LocalWeb::error(r,"Objet JSON requis.");return;}
    const auto value=doc.object();
    if (op=="stop") {
      if (browser && browser->id==value["id"].toString()) stopChat();
      LocalWeb::json(r,{});return;
    }
    if (op=="generate") {browserGenerate(value,std::move(r));return;}
    if (browserBlocked()) {LocalWeb::error(r,"Requête en cours. Réessayez après sa fin.",Status::Conflict);return;}
    if (op=="new") {
      const auto created=saved.save({},"Nouvelle discussion",{},"[]");
      if (created.isEmpty()) { LocalWeb::error(r,"Écriture impossible.",Status::InternalServerError);return;}
      emit browserHistoryChanged(created,false);
      LocalWeb::json(r,{{"id",created}});
    } else if (op=="delete") {
      const auto current=value["id"].toString();
      if (saved.load(current).isEmpty() || !saved.remove(current)) {
        LocalWeb::error(r,"Suppression impossible.",Status::NotFound);return;
      }
      emit browserHistoryChanged(current,true);
      LocalWeb::json(r,{});
    } else if (op=="model") {
      const auto profile=value["profile"].toInt(-1);
      bool valid=profile==0;
      for (const auto &m:browserState.value("models").toList())
        if (m.toMap().value("id").toInt()==profile) valid=true;
      if (!valid) {LocalWeb::error(r,"Profil indisponible.",Status::NotFound);return;}
      emit browserModelRequested(profile);
      LocalWeb::json(r,{});
    } else LocalWeb::error(r,"Route inconnue.",Status::NotFound);
  }
  static QVariantMap failure(const QString &why) {
    return {{"result", "Erreur : " + why}, {"label", "Action refusée : " + why}, {"data", QVariantMap()}};
  }
  static QString cli() {
    return QCoreApplication::applicationDirPath() + "/shinka";
  }

public:
  Bridge() {
    yumeHttp.setProxy(QNetworkProxy::NoProxy);
    browserHttp.setProxy(QNetworkProxy::NoProxy);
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
      principalSpeed.clear();
      serverError.clear();
      emit hosting(true, {});
    });
    connect(&server, &QProcess::finished, this,
            [this](int, QProcess::ExitStatus) {
              ownsServer = false;
              stopYume();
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
    resident.shutdown();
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
  QVariantMap shiko() const { return resident.info(); }
  Q_INVOKABLE bool startShiko(QString path,int threads,int context,int batch,QString cache) {
    if (task.state()!=QProcess::NotRunning || server.state()==QProcess::Starting) return false;
    resident.start(cli(),path,threads,context,batch,cache);
    return true;
  }
  Q_INVOKABLE void stopShiko() { resident.stop(); }
  Q_INVOKABLE void cancelShikoTest() { resident.cancel(); }
  Q_INVOKABLE bool testShiko(QString prompt) {
    if (action=="optimize" && task.state()!=QProcess::NotRunning) return false;
    resident.ask(std::move(prompt));
    return true;
  }
  Q_INVOKABLE QVariantMap shikoResources() {
    auto out=resources();
    double ram=0, vram=0;
    if (const auto pid=resident.pid(); pid>0)
      for (const auto child : children(pid)) {
        const auto [v,r]=footprint(child);
        vram+=v;ram+=r;
      }
    out["residentRam"]=ram;out["residentVram"]=vram;
    out["principalSpeed"]=ownsServer ? principalSpeed : QVariant();
    return out;
  }
  Q_INVOKABLE QVariantMap startBrowser(QString address,int port) {
    const QHostAddress ip(address.trimmed());
    if (ip.isNull() || port<1024 || port>65535) return {{"error","Adresse IP ou port invalide (1024 à 65535)."}};
    if (port==8787) return {{"error","Le port 8787 est réservé au moteur local."}};
    const auto error=localWeb.start(ip,port,[this](const QHttpServerRequest &req,QHttpServerResponder &&r){
      browserApi(req,std::move(r));
    });
    if (!error.isEmpty()) return {{"error",error}};
    return {{"addresses",localWeb.addresses(ip,port)}};
  }
  Q_INVOKABLE QString browserQr(QString address) {return LocalWeb::qr(address);}
  Q_INVOKABLE void stopBrowser() {
    if (browser) stopChat();
    localWeb.stop();
  }
  Q_INVOKABLE int utf8Bytes(QString text) { return text.toUtf8().size(); }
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
    if (start && resident.loading()) {
      emit hosting(false,"Attendez la fin du chargement de Shikō.");
      return;
    }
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
    if (stream || yumeReply)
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
    stream = (browser ? browserHttp : http).post(req, QJsonDocument(body).toJson(QJsonDocument::Compact));
    auto *r = stream.data();
    connect(r, &QNetworkReply::readyRead, this, [this, r] {
      if (r->error() == QNetworkReply::NoError) {
        pending += r->readAll();
        consume();
      }
    });
    connect(r, &QNetworkReply::finished, this, [this, r, tools] {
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
      if (browser) {browserDone(ok || stopped,stopped ? "stop" : ok ? finish : error);return;}
      if (tools && ok && !stopped && finish == "tool_calls" && !calls.isEmpty()) {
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
  Q_INVOKABLE void stopYume() {
    if (yumeReply) yumeReply->abort();
  }
  Q_INVOKABLE bool inferYume(QString policy, QString passage, int limit) {
    if (!ownsServer || stream || yumeReply || limit < 1 || limit > 1024)
      return false;
    auto req = prepare(QUrl("http://127.0.0.1:8787"), {}, "/v1/chat/completions");
    req.setTransferTimeout(180000);
    req.setHeader(QNetworkRequest::ContentTypeHeader, "application/json");
    const QJsonArray messages{QJsonObject{{"role","system"},{"content",policy}},
                              QJsonObject{{"role","user"},{"content",passage}}};
    const QJsonObject body{{"model","shinka"},{"messages",messages},{"temperature",0.0},
                           {"max_tokens",limit},{"stream",false},{"reasoning_effort","none"}};
    yumeReply = yumeHttp.post(req,QJsonDocument(body).toJson(QJsonDocument::Compact));
    auto *reply = yumeReply.data();
    connect(reply,&QNetworkReply::finished,this,[this,reply] {
      yumeReply = nullptr;
      const auto bytes = reply->readAll();
      const auto doc = QJsonDocument::fromJson(bytes).object();
      const auto choice = doc["choices"].toArray().at(0).toObject();
      const auto message = choice["message"].toObject();
      QString error;
      if (reply->error() != QNetworkReply::NoError) error = reply->errorString();
      else if (choice["finish_reason"] != "stop" || message.contains("tool_calls") ||
               !message["content"].isString()) error = "Réponse Yume incomplète ou invalide.";
      reply->deleteLater();
      emit yumeResult(error,message["content"].toString(),doc["usage"].toObject().toVariantMap());
    });
    connect(reply,&QNetworkReply::downloadProgress,this,[reply](qint64 bytes,qint64) {
      if (bytes > 65536) reply->abort();
    });
    return true;
  }
  // Canal privé vers le cœur. Aucune opération mémoire dans les outils du LLM.
  Q_INVOKABLE QVariantMap memory(QVariantMap request) {
    QProcess proc;
    proc.start(cli(), {"memory"});
    proc.write(QJsonDocument(QJsonObject::fromVariantMap(request)).toJson(QJsonDocument::Compact));
    proc.closeWriteChannel();
    if (!proc.waitForFinished(3000)) {
      proc.kill();
      proc.waitForFinished();
      return {{"error", "Mémoire locale indisponible."}};
    }
    if (proc.exitStatus() != QProcess::NormalExit || proc.exitCode() != 0)
      return {{"error", message(proc.readAllStandardError())}};
    QJsonParseError parse;
    const auto doc = QJsonDocument::fromJson(proc.readAllStandardOutput(), &parse);
    if (!doc.isObject()) return {{"error", "Réponse mémoire illisible."}};
    return doc.object().toVariantMap();
  }
  // Les grandes archives utilisent un processus asynchrone dédié.
  Q_INVOKABLE void transferMemory(bool importing, QString path) {
    auto *job = new QProcess(this);
    connect(job, &QProcess::errorOccurred, this, [this,job](QProcess::ProcessError e) {
      if (e == QProcess::FailedToStart) {
        emit memoryTransferred(job->errorString());
        job->deleteLater();
      }
    });
    connect(job, &QProcess::finished, this, [this,job](int code,QProcess::ExitStatus status) {
      QString error;
      if (status != QProcess::NormalExit || code != 0) {
        error = message(job->readAllStandardError());
        if (error.isEmpty()) error = "Transfert mémoire interrompu.";
      }
      emit memoryTransferred(error);
      job->deleteLater();
    });
    job->start(cli(), {"memory"});
    job->write(QJsonDocument(QJsonObject{{"op", importing ? "import" : "export"}, {"path", path}}).toJson());
    job->closeWriteChannel();
  }
  Q_INVOKABLE QVariantMap discussion(QString id) { return saved.load(id); }
  Q_INVOKABLE QString saveDiscussion(QString id, QString title, QString model,
                                     QString messages, int toolBudget) {
    return saved.save(id, title, model, messages, files.path(), files.access(), toolBudget);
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
  Q_INVOKABLE bool deleteDiscussion(QString id) { return (!browser || browser->id!=id) && saved.remove(id); }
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
  void memoryTransferred(QString error);
  void yumeResult(QString error, QString output, QVariantMap usage);
  void shikoChanged();
  void browserBusyChanged();
  void browserHistoryChanged(QString id,bool deleted);
  void browserModelRequested(int profile);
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
