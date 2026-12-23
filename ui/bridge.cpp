#include "bridge.h"
#include <QDesktopServices>
#include <QDir>
#include <QJsonDocument>
#include <QNetworkProxy>
#include <QStandardPaths>
#include <QTextBlock>
#include <QTextCursor>
#include <QThread>
#include <cstdio>

QString Bridge::themeDir() {
  return QStandardPaths::writableLocation(
             QStandardPaths::GenericConfigLocation) +
         "/sora";
}

QString Bridge::message(const QByteArray &raw) {
  for (const auto &line : raw.split('\n')) {
    const auto error = QJsonDocument::fromJson(line).object()["error"];
    if (error.isString())
      return error.toString();
  }
  return QString::fromUtf8(raw.trimmed());
}

QString Bridge::cli() {
  return QCoreApplication::applicationDirPath() + "/shinka";
}

void Bridge::readServerLog(bool ended) {
  const auto chunk = server.readAllStandardError();
  if (!chunk.isEmpty()) {
    std::fwrite(chunk.constData(), 1, chunk.size(), stderr);
    std::fflush(stderr);
    serverPending += chunk;
  }
  QString latest;
  while (!serverPending.isEmpty()) {
    const auto end = serverPending.indexOf('\n');
    if (end < 0 && !ended && serverPending.size() < 65536)
      break;
    const auto line = end < 0 ? serverPending : serverPending.left(end);
    serverPending.remove(0, end < 0 ? line.size() : end + 1);
    if (const auto error = QJsonDocument::fromJson(line).object()["error"];
        error.isString())
      serverError = error.toString();
    if (!line.trimmed().isEmpty())
      latest = QString::fromUtf8(line.trimmed().left(300));
  }
  if (!latest.isEmpty())
    emit serverLog(latest);
}

Bridge::Bridge() {
  yumeHttp.setProxy(QNetworkProxy::NoProxy);
  browserHttp.setProxy(QNetworkProxy::NoProxy);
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
  connect(&server, &QProcess::readyReadStandardError, this,
          [this] { readServerLog(false); });
  connect(&server, &QProcess::started, this, [this] {
    ownsServer = true;
    principalSpeed.clear();
    serverError.clear();
    serverPending.clear();
    emit hosting(true, {});
  });
  connect(&server, &QProcess::finished, this,
          [this](int, QProcess::ExitStatus) {
            readServerLog(true);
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

QSettings Bridge::settings() {
  return QSettings(QStandardPaths::writableLocation(QStandardPaths::GenericConfigLocation) + "/shinka/shinka.conf", QSettings::IniFormat);
}

bool Bridge::internet() const { return settings().value("Chat/internet", false).toBool(); }

void Bridge::setInternet(bool on) {
  if (on == internet())
    return;
  settings().setValue("Chat/internet", on);
  emit internetChanged();
}

bool Bridge::dark() const {
  return QSettings(themeDir() + "/theme.conf", QSettings::IniFormat)
      .value("Theme/dark", true)
      .toBool();
}

Bridge::~Bridge() {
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

int Bridge::threads() { return QThread::idealThreadCount(); }

int Bridge::utf8Bytes(QString text) { return text.toUtf8().size(); }

QString Bridge::localPath(QUrl url) { return url.toLocalFile(); }

QVariantList Bridge::discussions(QString query) { return saved.list(query); }

QVariantMap Bridge::discussion(QString id) { return saved.load(id); }

QString Bridge::saveDiscussion(QString id, QString title, QString model,
                                     QString messages, int toolBudget) {
  return saved.save(id, title, model, messages, tools.folder(), tools.access(), toolBudget);
}

bool Bridge::deleteDiscussion(QString id) { return (!browser || browser->id!=id) && saved.remove(id); }

void Bridge::airy(QQuickTextDocument *quick) {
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

void Bridge::openLink(QUrl url) {
  if (url.scheme() == "https" || url.scheme() == "http")
    QDesktopServices::openUrl(url);
}
