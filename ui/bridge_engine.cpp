#include "bridge.h"
#include <QDateTime>
#include <QElapsedTimer>
#include <QFile>
#include <QJsonDocument>
#include <QNetworkReply>
#include <QTimer>

QString Bridge::check(const QUrl &url, const QString &token) {
  const bool local = url.host() == "127.0.0.1" || url.host() == "::1";
  if (!url.isValid() || url.host().isEmpty() || !url.userInfo().isEmpty() ||
      (url.scheme() != "https" && !(local && url.scheme() == "http")) ||
      (!local && token.isEmpty()))
    return "Adresse invalide. À distance, il faut une adresse HTTPS et un "
           "jeton.";
  return {};
}

QNetworkRequest Bridge::prepare(QUrl url, const QString &token,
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

void Bridge::consume() {
  QString text, thought;
  for (qsizetype end; (end = pending.indexOf('\n')) >= 0;) {
    const auto line = pending.left(end).trimmed();
    pending.remove(0, end + 1);
    if (!line.startsWith("data:"))
      continue;
    const auto data = line.mid(5).trimmed();
    if (data == "[DONE]") {
      streamEnded = true;
      continue;
    }
    const auto event = QJsonDocument::fromJson(data).object();
    if (event.contains("error")) {
      const auto error = event["error"];
      const auto message = error.isString() ? error.toString() : error.toObject()["message"].toString();
      streamError = message.isEmpty() ? "Erreur dans le flux du moteur." : message.left(300);
      continue;
    }
    if (const auto t = event["timings"].toObject(); !t.isEmpty()) {
      timings = t;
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

void Bridge::execute(QString name, QStringList args) {
  if (task.state() != QProcess::NotRunning) {
    emit result(name, false, "Une opération est déjà en cours.");
    return;
  }
  errors.clear();
  action = name;
  task.start(cli(), args);
}

void Bridge::cancel() {
  if (task.state() == QProcess::Running)
    task.terminate();
}

void Bridge::host(bool start, int port, int profile, int context, QStringList extra) {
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

void Bridge::request(QString base, QString token, QString endpoint) {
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

// Mesure facultative : SHINKA_TRACE désigne un fichier JSONL, une ligne par requête.
// Aucun contenu de discussion n'y est écrit, seulement des tailles et des compteurs.
static void trace(const QJsonObject &row) {
  static const auto path = qEnvironmentVariable("SHINKA_TRACE");
  if (path.isEmpty())
    return;
  QFile f(path);
  if (f.open(QIODevice::Append | QIODevice::WriteOnly, QFile::ReadOwner | QFile::WriteOwner))
    f.write(QJsonDocument(row).toJson(QJsonDocument::Compact) + '\n');
}

void Bridge::chat(QString base, QString token, QString messages,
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
  streamError.clear();
  streamEnded = false;
  calls = {};
  timings = {};
  stopped = false;
  const auto sent = QJsonDocument(body).toJson(QJsonDocument::Compact);
  const QJsonObject shape{{"messages", body["messages"].toArray().size()}, {"bytes", sent.size()},
                          {"tools", body.contains("tools")}, {"max_tokens", limit}};
  stream = (browser ? browserHttp : http).post(req, sent);
  auto *r = stream.data();
  QElapsedTimer elapsed;
  elapsed.start();
  connect(r, &QNetworkReply::readyRead, this, [this, r] {
    if (r->attribute(QNetworkRequest::HttpStatusCodeAttribute).toInt() == 200) {
      pending += r->readAll();
      consume();
    }
  });
  connect(r, &QNetworkReply::finished, this, [this, r, tools, elapsed, shape] {
    const auto status =
        r->attribute(QNetworkRequest::HttpStatusCodeAttribute).toInt();
    if (status == 200) {
      pending += r->readAll() + '\n';
      consume();
    }
    const bool ok = status == 200 && r->error() == QNetworkReply::NoError &&
                    streamError.isEmpty() && (streamEnded || !finish.isEmpty());
    auto error = r->errorString();
    if (!streamError.isEmpty()) {
      error = streamError;
    } else if (status == 200 && !ok && !stopped) {
      error = r->error() == QNetworkReply::NoError
                  ? "Le flux de génération s’est terminé sans indication de fin."
                  : "Flux de génération interrompu : " + error;
    } else if (status == 400) {
      const auto info = QJsonDocument::fromJson(r->readAll()).object()["error"].toObject();
      error = info.isEmpty() || info["type"].toString().contains("context")
                  ? "La discussion est trop longue pour ce modèle. Commencez-en une nouvelle."
                  : "Demande refusée par le modèle : " + info["message"].toString().left(300);
    } else if (status == 413) {
      error = "La requête dépasse la taille maximale acceptée par le serveur.";
    }
    if (!ok && !stopped)
      qWarning("Shinka · génération interrompue · HTTP %d · Qt %d · %lld ms · fin SSE %d",
               status, int(r->error()), static_cast<long long>(elapsed.elapsed()), int(streamEnded));
    auto row = shape;
    row["time"] = QDateTime::currentDateTime().toString(Qt::ISODateWithMs);
    row["ms"] = elapsed.elapsed();
    row["status"] = status;
    row["ok"] = ok;
    row["stopped"] = stopped;
    row["finish"] = finish;
    row["error"] = ok || stopped ? QString() : error.left(200);
    row["tool_calls"] = calls.size();
    row["browser"] = bool(browser);
    for (const auto *k : {"prompt_n", "cache_n", "predicted_n", "prompt_ms", "predicted_ms"})
      row[k] = timings[k];
    trace(row);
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

void Bridge::stopChat() {
  if (stream) {
    stopped = true;
    stream->abort();
  }
}
