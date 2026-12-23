#pragma once

#include <functional>
#include "web.h"

// Autorisations de la discussion active et opérations en attente de validation.
class ToolAccess {
  std::function<bool()> internet;
  std::function<void(QVariantMap)> done;
  Files files;
  Web web;
  QJsonObject waiting;
  bool filesRead = false;
  static QVariantMap failure(const QString &why);

public:
  ToolAccess(std::function<bool()> internet, std::function<void(QVariantMap)> done);
  QString openFolder(QString path, int level);
  void setAccess(int level);
  QString folder();
  int access();
  QJsonArray available() const;
  bool hasTools();
  void resetTools(bool read);
  void resetRead();
  void allowLinks(QString text);
  void runTool(QString name, QString arguments, int limit);
  void approveTool();
  void stopTool();
  QString undoWrite(QString data);
};
