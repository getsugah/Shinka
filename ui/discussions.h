// Discussions enregistrées : un fichier JSON par discussion, lisible par son seul propriétaire.
#pragma once
#include <QDateTime>
#include <QDir>
#include <QFile>
#include <QHash>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSaveFile>
#include <QStandardPaths>
#include <QUuid>
#include <QVariantMap>
#include <algorithm>
#include <sys/stat.h>

class Discussions {
  // Chaque enregistrement remplace le fichier : son inode change, même dans la même milliseconde.
  static QByteArray stamp(const QString &path) {
    struct stat s {};
    if (::stat(QFile::encodeName(path).constData(), &s) != 0)
      return {};
    return QByteArray::number(qulonglong(s.st_ino)) + ':' + QByteArray::number(qlonglong(s.st_mtim.tv_sec)) + '.' +
           QByteArray::number(qlonglong(s.st_mtim.tv_nsec)) + ':' + QByteArray::number(qlonglong(s.st_size));
  }
  struct Entry {
    QByteArray read;
    QJsonObject data;
  };
  QHash<QString, Entry> cache;

  static QString dir() {
    return QStandardPaths::writableLocation(
               QStandardPaths::GenericDataLocation) +
           "/shinka/discussions";
  }
  // Vide si l'identifiant n'est pas un UUID : il sert de nom de fichier.
  static QString file(const QString &id) {
    const QUuid uuid(id);
    return uuid.isNull() ? QString()
                         : dir() + "/" + uuid.toString(QUuid::WithoutBraces) + ".json";
  }
  // Sans casse ni accents, en gardant une lettre pour une lettre (positions de l'extrait).
  static QString fold(const QString &text) {
    QString out = text;
    for (auto &c : out) {
      const auto base = c.decomposition();
      c = (base.isEmpty() || c.decompositionTag() != QChar::Canonical ? c : base.at(0)).toLower();
    }
    return out;
  }
  void refresh() {
    QHash<QString, Entry> next;
    for (const auto &info : QDir(dir()).entryInfoList({"*.json"}, QDir::Files)) {
      const auto id = info.completeBaseName();
      if (const auto old = cache.constFind(id);
          old != cache.cend() && old->read == stamp(info.filePath())) {
        next.insert(id, *old);
        continue;
      }
      QFile f(info.filePath());
      if (file(id).isEmpty() || !f.open(QIODevice::ReadOnly))
        continue;
      const auto data = QJsonDocument::fromJson(f.readAll()).object();
      if (data["messages"].isArray())
        next.insert(id, {stamp(info.filePath()), data});
    }
    cache = next;
  }

public:
  // Les plus récentes d'abord. Avec une recherche : tous les mots, dans le titre ou les messages.
  QVariantList list(const QString &query) {
    refresh();
    const auto words = fold(query.normalized(QString::NormalizationForm_C)).split(' ', Qt::SkipEmptyParts);
    QVariantList rows;
    for (auto it = cache.cbegin(); it != cache.cend(); ++it) {
      const auto &d = it->data;
      QVariantMap row{{"id", it.key()}, {"title", d["title"].toString()}, {"model", d["model"].toString()},
                      {"updated", d["updated"].toDouble()}, {"match", -1}, {"snippet", ""}};
      if (!words.isEmpty()) {
        auto missing = words;
        const auto title = fold(d["title"].toString());
        missing.removeIf([&](const QString &w) { return title.contains(w); });
        const auto messages = d["messages"].toArray();
        qsizetype best = 0;
        for (int i = 0; i < messages.size(); ++i) {
          const auto text = messages[i].toObject()["text"].toString();
          const auto folded = fold(text);
          qsizetype found = 0, first = -1;
          for (const auto &w : words) {
            const auto at = folded.indexOf(w);
            if (at < 0)
              continue;
            ++found;
            first = first < 0 ? at : std::min(first, at);
          }
          missing.removeIf([&](const QString &w) { return folded.contains(w); });
          if (found > best) {  // message contenant le plus de mots cherchés
            best = found;
            const auto from = std::max<qsizetype>(0, first - 24);
            row["match"] = i;
            row["snippet"] = QString((from ? "…" : "") + text.mid(from, 120).simplified());
          }
        }
        if (!missing.isEmpty())
          continue;
      }
      rows << row;
    }
    std::sort(rows.begin(), rows.end(), [](const QVariant &a, const QVariant &b) {
      return a.toMap()["updated"].toDouble() > b.toMap()["updated"].toDouble();
    });
    return rows;
  }
  QVariantMap load(const QString &id) {
    refresh();
    return cache.value(id).data.toVariantMap();
  }
  // Identifiant de la discussion, vide si l'écriture a échoué.
  QString save(QString id, const QString &title, const QString &model, const QString &messages,
               const QString &folder = {}, int access = 0, int toolBudget = 0) {
    if (id.isEmpty())
      id = QUuid::createUuid().toString(QUuid::WithoutBraces);
    const auto path = file(id);
    if (path.isEmpty() || !QDir().mkpath(dir()))
      return {};
    QFile::setPermissions(dir(), QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner);
    if (toolBudget == 0) {
      // Le client web réécrit les messages d'une discussion sans changer ses réglages.
      QFile prior(path);
      if (prior.open(QIODevice::ReadOnly))
        toolBudget = QJsonDocument::fromJson(prior.readAll()).object()["tool_budget"].toInt();
    }
    if (toolBudget != 50 && toolBudget != 100 && toolBudget != 200)
      toolBudget = 20;
    const QJsonObject data{{"title", title}, {"model", model},
                           {"updated", double(QDateTime::currentMSecsSinceEpoch())},
                           {"folder", folder},
                           {"access", std::min(access, 2)},
                           {"tool_budget", toolBudget},
                           {"messages", QJsonDocument::fromJson(messages.toUtf8()).array()}};
    QSaveFile f(path);
    if (!f.open(QIODevice::WriteOnly))
      return {};
    f.setPermissions(QFile::ReadOwner | QFile::WriteOwner);
    f.write(QJsonDocument(data).toJson(QJsonDocument::Compact));
    cache.remove(QFileInfo(path).completeBaseName());  // deux écritures peuvent porter la même date
    return f.commit() ? id : QString();
  }
  bool remove(const QString &id) {
    const auto path = file(id);
    return !path.isEmpty() && QFile::remove(path);
  }
};
