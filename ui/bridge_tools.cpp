#include "bridge.h"
#include <QJsonDocument>

ToolAccess::ToolAccess(std::function<bool()> internet, std::function<void(QVariantMap)> done)
    : internet(std::move(internet)), done(std::move(done)) {
  QObject::connect(&web, &Web::done, &web, this->done);
}

QVariantMap ToolAccess::failure(const QString &why) {
  return {{"result", "Erreur : " + why}, {"label", "Action refusée : " + why}, {"data", QVariantMap()}};
}

QString ToolAccess::openFolder(QString path, int level) { return files.open(path, level); }

void ToolAccess::setAccess(int level) { files.setLevel(level); }

QString ToolAccess::folder() { return files.path(); }

int ToolAccess::access() { return files.access(); }

QJsonArray ToolAccess::available() const {
  auto list = files.tools();
  if (internet())
    for (const auto &tool : Web::tools())
      list << tool;
  return list;
}

bool ToolAccess::hasTools() { return !available().isEmpty(); }

void ToolAccess::resetTools(bool read) {
  stopTool();
  web.forget();
  filesRead = read;
}

void ToolAccess::resetRead() { filesRead = true; }

void ToolAccess::allowLinks(QString text) { web.allow(text); }

void ToolAccess::runTool(QString name, QString arguments, int limit) {
  const auto doc = QJsonDocument::fromJson(arguments.toUtf8());
  const auto args = doc.object();
  waiting = {};
  if (!doc.isObject())
    done(failure("demande du modèle illisible"));
  else if (files.owns(name)) {
    filesRead = filesRead || files.access() != Files::None;
    done(files.call(name, args, limit));
  } else if (!Web::owns(name) || !internet())
    done(failure("outil non autorisé"));
  else if (filesRead && name == "web_search") {
    waiting = {{"args", args}, {"limit", limit}};
    done({{"ask", true},
                   {"title", "Rechercher sur Internet"},
                   {"diff", QVariantList{QVariantMap{{"kind", " "}, {"text", args["query"].toString().simplified().left(200)}}}}});
  } else
    web.call(name, args, limit);
}

void ToolAccess::approveTool() {
  if (waiting.isEmpty()) {
    done(files.apply());
    return;
  }
  const auto call = std::exchange(waiting, {});
  web.call("web_search", call["args"].toObject(), call["limit"].toInt());
}

void ToolAccess::stopTool() {
  waiting = {};
  files.drop();
  web.stop();
}

QString ToolAccess::undoWrite(QString data) {
  return Files::undo(QJsonDocument::fromJson(data.toUtf8()).object().toVariantMap());
}

QString Bridge::openFolder(QString path, int level) { return tools.openFolder(path, level); }
void Bridge::setAccess(int level) { tools.setAccess(level); }
QString Bridge::folder() { return tools.folder(); }
int Bridge::access() { return tools.access(); }
QJsonArray Bridge::available() const { return tools.available(); }
bool Bridge::hasTools() { return tools.hasTools(); }
void Bridge::resetTools(bool read) { tools.resetTools(read); }
void Bridge::resetRead() { tools.resetRead(); }
void Bridge::allowLinks(QString text) { tools.allowLinks(text); }
void Bridge::runTool(QString name, QString arguments, int limit) { tools.runTool(name, arguments, limit); }
void Bridge::approveTool() { tools.approveTool(); }
void Bridge::stopTool() { tools.stopTool(); }
QString Bridge::undoWrite(QString data) { return tools.undoWrite(data); }
