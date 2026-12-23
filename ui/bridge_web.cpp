#include "bridge.h"
#include <QDate>
#include <QJsonDocument>
#include <QLocale>
#include <QUrlQuery>

bool Bridge::browserBusy() const { return bool(browser); }

QByteArray Bridge::lineJson(const QJsonObject &o) {
  return QJsonDocument(o).toJson(QJsonDocument::Compact)+'\n';
}

QString Bridge::jsonText(const QJsonArray &a) {
  return QString::fromUtf8(QJsonDocument(a).toJson(QJsonDocument::Compact));
}

void Bridge::browserDone(bool ok,const QString &why) {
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

bool Bridge::browserBlocked() const {
  return stream || yumeReply || browser || browserState.value("busy").toBool() ||
    (!ownsServer && server.state()!=QProcess::NotRunning);
}

void Bridge::browserGenerate(const QJsonObject &v,QHttpServerResponder &&r) {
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
  // Même identité que l'application, sans outils : le navigateur n'a accès ni aux fichiers ni au web.
  auto system=QString(identity).replace("{day}",QLocale(QLocale::French,QLocale::France).toString(QDate::currentDate(),"dddd d MMMM yyyy"));
  // Dans un très petit contexte, le message en cours passe avant la consigne.
  if (text.toUtf8().size()+128+system.toUtf8().size()>context-limit) system.clear();
  int room=context-limit-64-int(system.toUtf8().size());
  for (qsizetype i=history.size();i>0;--i) {
    const auto m=history[i-1].toObject();
    const auto role=m["role"].toString(), content=m["text"].toString();
    if (role=="summary" && !content.isEmpty()) {
      // Comme Context.history : le résumé remplace ce qui le précède.
      const auto text="Résumé de la discussion jusqu'ici :\n"+content;
      if (room<int(text.toUtf8().size())+16) break;
      if (!messages.isEmpty() && messages.first().toObject()["role"]=="user") {
        auto first=messages.first().toObject();
        first["content"]=text+"\n\n"+first["content"].toString();
        messages[0]=first;
      } else messages.prepend(QJsonObject{{"role","user"},{"content",text}});
      break;
    }
    if (content.isEmpty() || (role!="user" && role!="assistant")) continue;
    room-=content.toUtf8().size()+16;
    if (room<0) break;
    messages.prepend(QJsonObject{{"role",role},{"content",content}});
  }
  while (messages.size()>1 && messages.first().toObject()["role"]!="user") messages.removeFirst();
  if (!system.isEmpty()) messages.prepend(QJsonObject{{"role","system"},{"content",system}});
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

void Bridge::browserApi(const QHttpServerRequest &req,QHttpServerResponder &&r) {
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

QVariantMap Bridge::startBrowser(QString address,int port) {
  const QHostAddress ip(address.trimmed());
  if (ip.isNull() || port<1024 || port>65535) return {{"error","Adresse IP ou port invalide (1024 à 65535)."}};
  if (port==8787) return {{"error","Le port 8787 est réservé au moteur local."}};
  const auto error=localWeb.start(ip,port,[this](const QHttpServerRequest &req,QHttpServerResponder &&r){
    browserApi(req,std::move(r));
  });
  if (!error.isEmpty()) return {{"error",error}};
  return {{"addresses",localWeb.addresses(ip,port)}};
}

QString Bridge::browserQr(QString address) {return LocalWeb::qr(address);}

void Bridge::stopBrowser() {
  if (browser) stopChat();
  localWeb.stop();
}
