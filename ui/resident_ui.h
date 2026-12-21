#pragma once

#include <QJsonDocument>
#include <QJsonArray>
#include <QJsonObject>
#include <QNetworkAccessManager>
#include <QNetworkProxy>
#include <QNetworkReply>
#include <QPointer>
#include <QProcess>
#include <QVariantMap>
#include <algorithm>
#include <functional>
#include <signal.h>
#include <sys/prctl.h>
#include <unistd.h>

class ResidentUi : public QObject {
  QProcess process;
  QNetworkAccessManager network;
  QPointer<QNetworkReply> request;
  std::function<void()> changed;
  QString state="off", socket, error, answer, stderrTail;
  QVariant speed, promptSpeed, loadMs, estimate;
  int context=0;
  bool cancelled=false;

  void closeRequest() {
    if (!request) return;
    auto *r=request.data();
    request=nullptr;
    r->abort();
  }
  void exited(QString failure) {
    closeRequest();
    socket.clear();
    state=failure.isEmpty() ? "off" : "error";
    error=std::move(failure);
    changed();
  }
  static QString diagnostic(const QString &tail) {
    const auto lines=tail.split('\n',Qt::SkipEmptyParts);
    for (auto it=lines.crbegin(); it!=lines.crend(); ++it) {
      const auto obj=QJsonDocument::fromJson(it->toUtf8()).object();
      if (obj["error"].isString()) return obj["error"].toString();
    }
    return lines.isEmpty() ? QString("Le moteur résident s’est arrêté.") : lines.last().left(450);
  }
public:
  explicit ResidentUi(std::function<void()> update):changed(std::move(update)) {
    network.setProxy(QNetworkProxy::NoProxy);
    const auto parent=::getpid();
    process.setChildProcessModifier([parent] {
      if (::prctl(PR_SET_PDEATHSIG,SIGTERM)!=0 || ::getppid()!=parent) ::_exit(125);
    });
    connect(&process,&QProcess::readyReadStandardOutput,this,[this] {
      process.setReadChannel(QProcess::StandardOutput);
      while (process.canReadLine()) {
        const auto data=QJsonDocument::fromJson(process.readLine()).object();
        if (state!="loading" || data["state"]!="ready") continue;
        const auto path=data["socket"].toString();
        if (!path.startsWith("/tmp/shiko-") || !path.endsWith("/model.sock")) continue;
        socket=path;
        loadMs=data["load_ms"].toVariant();
        estimate=data["estimate_bytes"].toVariant();
        state="ready";
        changed();
      }
    });
    connect(&process,&QProcess::readyReadStandardError,this,[this] {
      stderrTail=(stderrTail+QString::fromUtf8(process.readAllStandardError())).right(4096);
    });
    connect(&process,&QProcess::finished,this,[this](int, QProcess::ExitStatus) {
      stderrTail+=QString::fromUtf8(process.readAllStandardError());
      exited(state=="stopping" ? QString() : diagnostic(stderrTail));
    });
    connect(&process,&QProcess::errorOccurred,this,[this](QProcess::ProcessError failure) {
      if (failure==QProcess::FailedToStart) exited(process.errorString());
    });
  }
  QVariantMap info() const {
    return {{"state",state},{"answer",answer},{"error",error},{"busy",!request.isNull()},
            {"speed",speed},{"promptSpeed",promptSpeed},{"loadMs",loadMs},{"estimate",estimate}};
  }
  bool loading() const { return state=="loading"; }
  bool generating() const { return !request.isNull(); }
  qint64 pid() const { return process.processId(); }

  void start(const QString &cli,const QString &model,int threads,int ctx,int batch,const QString &kv) {
    if (process.state()!=QProcess::NotRunning) return;
    network.clearConnectionCache();
    error.clear(); answer.clear(); stderrTail.clear();
    speed.clear(); promptSpeed.clear(); loadMs.clear(); estimate.clear();
    context=ctx; state="loading";
    process.start(cli,{"resident","--model",model,"--threads",QString::number(threads),
                       "--context",QString::number(ctx),"--batch",QString::number(batch),"--kv-type",kv});
    changed();
  }
  void stop() {
    if (process.state()==QProcess::NotRunning) return;
    state="stopping";
    closeRequest();
    process.terminate();
    changed();
  }
  void shutdown() {
    stop();
    if (process.state()!=QProcess::NotRunning && !process.waitForFinished(1500)) {
      process.kill();
      process.waitForFinished(1000);
    }
  }
  void cancel() {
    if (request) {
      cancelled=true;
      request->abort();
    }
  }
  void ask(QString prompt) {
    if (state!="ready" || request) return;
    prompt=prompt.trimmed();
    if (prompt.isEmpty()) return;
    const int limit=std::min(128,context/4);
    // Marge pour le gabarit et un encodage prudent à un octet par token.
    if (prompt.toUtf8().size()+limit+64>context) {
      error="Message trop long pour le contexte de Shikō.";
      changed(); return;
    }
    error.clear(); answer.clear(); speed.clear(); promptSpeed.clear(); cancelled=false;
    QNetworkRequest req(QUrl("unix+http://localhost/v1/chat/completions"));
    req.setAttribute(QNetworkRequest::FullLocalServerNameAttribute,socket);
    req.setAttribute(QNetworkRequest::RedirectPolicyAttribute,QNetworkRequest::ManualRedirectPolicy);
    req.setTransferTimeout(120000);
    req.setHeader(QNetworkRequest::ContentTypeHeader,"application/json");
    const QJsonObject body{{"model","shinka"},{"max_tokens",limit},{"stream",false},{"temperature",0},
        {"timings_per_token",true},{"cache_prompt",false},
        {"messages",QJsonArray{QJsonObject{{"role","user"},{"content",prompt}}}}};
    request=network.post(req,QJsonDocument(body).toJson(QJsonDocument::Compact));
    auto *r=request.data();
    connect(r,&QNetworkReply::downloadProgress,this,[r](qint64 bytes,qint64){
      if (bytes>256*1024) r->abort();
    });
    connect(r,&QNetworkReply::finished,this,[this,r] {
      r->deleteLater();
      if (request!=r) return;
      request=nullptr;
      const auto data=QJsonDocument::fromJson(r->readAll()).object();
      if (cancelled) error="Test interrompu.";
      else if (r->error()!=QNetworkReply::NoError) {
        const auto detail=data["error"].toObject()["message"].toString();
        error=detail.isEmpty() ? r->errorString() : detail.left(450);
      } else {
        const auto result=data["choices"].toArray().at(0).toObject()["message"].toObject();
        answer=result["content"].toString();
        if (answer.trimmed().isEmpty()) answer=result["reasoning_content"].toString();
        if (answer.trimmed().isEmpty()) error="Le moteur n’a renvoyé aucun texte.";
        const auto times=data["timings"].toObject();
        speed=times["predicted_per_second"].toVariant();
        promptSpeed=times["prompt_per_second"].toVariant();
      }
      changed();
    });
    changed();
  }
};
