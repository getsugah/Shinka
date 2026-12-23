#include "bridge.h"
#include <QJsonDocument>
#include <QNetworkReply>

void Bridge::stopYume() {
  if (yumeReply) yumeReply->abort();
}

bool Bridge::inferYume(QString policy, QString passage, int limit) {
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

QVariantMap Bridge::memory(QVariantMap request) {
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

void Bridge::transferMemory(bool importing, QString path) {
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
