// Accès du modèle à un seul dossier, choisi par l'utilisateur.
// Le noyau refuse toute sortie du dossier (openat2, RESOLVE_BENEATH, sans lien symbolique).
// Aucune suppression, aucune commande. L'ancienne version d'un fichier modifié est conservée.
#pragma once
#include <QCryptographicHash>
#include <QDateTime>
#include <QDir>
#include <QElapsedTimer>
#include <QFile>
#include <QJsonArray>
#include <QJsonObject>
#include <QStandardPaths>
#include <QUuid>
#include <QVariantMap>
#include <algorithm>
#include <cerrno>
#include <dirent.h>
#include <fcntl.h>
#include <functional>
#include <linux/openat2.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <unistd.h>
#include <vector>

class Files {
public:
  enum Level { None, Read, Ask, Free };

private:
  class Fd {
    int n;

  public:
    explicit Fd(int fd = -1) : n(fd) {}
    Fd(Fd &&o) noexcept : n(o.n) { o.n = -1; }
    Fd &operator=(Fd &&o) noexcept {
      std::swap(n, o.n);
      return *this;
    }
    ~Fd() {
      if (n >= 0)
        ::close(n);
    }
    operator int() const { return n; }
  };
  struct Plan {
    QString path;
    QByteArray before, after;
    bool exists = false, ready = false;
  };
  static constexpr qint64 maxFile = 1024 * 1024;
  Fd root;
  QString folder;
  int level = None;
  Plan plan;

  static QVariantMap answer(const QString &result, const QString &label, QVariantMap data = {}) {
    return {{"result", result}, {"label", label}, {"data", data}};
  }
  static QVariantMap refuse(const QString &why, const QString &label) {
    return {{"result", "Erreur : " + why}, {"label", label + " : " + why}, {"data", QVariantMap()}};
  }
  // Chemin relatif propre, vide s'il est refusé. Les fichiers cachés (clés, réglages) sont exclus.
  static QString clean(QString path) {
    path = path.trimmed();
    while (path.startsWith("./"))
      path.remove(0, 2);
    while (path.size() > 1 && path.endsWith('/'))
      path.chop(1);
    if (path.isEmpty() || path == ".")
      return ".";
    if (path.size() > 1000 || path.startsWith('/'))
      return {};
    for (const auto c : path)
      if (c.category() == QChar::Other_Control || c.category() == QChar::Other_Format)
        return {};
    for (const auto &part : path.split('/'))
      if (part.isEmpty() || part.startsWith('.'))
        return {};
    return path;
  }
  static Fd beneath(int base, const QString &path, int flags) {
    open_how how{};
    how.flags = flags | O_CLOEXEC | O_NOFOLLOW;
    how.resolve = RESOLVE_BENEATH | RESOLVE_NO_SYMLINKS | RESOLVE_NO_MAGICLINKS;
    return Fd(int(syscall(SYS_openat2, base, QFile::encodeName(path).constData(), &how, sizeof how)));
  }
  static bool slurp(int base, const QString &path, QByteArray &out, QString &error) {
    const Fd fd = beneath(base, path, O_RDONLY | O_NONBLOCK);
    struct stat st;
    if (fd < 0 || fstat(fd, &st) != 0) {
      error = errno == ENOENT ? "fichier introuvable" : "fichier inaccessible";
      return false;
    }
    if (!S_ISREG(st.st_mode)) {
      error = "ce n'est pas un fichier";
      return false;
    }
    if (st.st_size > maxFile) {
      error = "fichier trop gros (1 Mo au maximum)";
      return false;
    }
    QFile f;
    if (!f.open(fd, QIODevice::ReadOnly, QFileDevice::DontCloseHandle)) {
      error = "fichier inaccessible";
      return false;
    }
    out = f.read(maxFile + 1);
    if (out.size() > maxFile) {
      error = "fichier trop gros (1 Mo au maximum)";
      return false;
    }
    return true;
  }
  static bool isText(const QByteArray &raw) {
    return !raw.contains('\0') && QString::fromUtf8(raw).toUtf8() == (raw.startsWith("\xEF\xBB\xBF") ? raw.mid(3) : raw);
  }
  static QByteArray sum(const QByteArray &raw) {
    return QCryptographicHash::hash(raw, QCryptographicHash::Sha256).toHex();
  }
  static QString store() {
    return QStandardPaths::writableLocation(QStandardPaths::GenericDataLocation) + "/shinka/sauvegardes";
  }
  static QString keep(const QByteArray &raw) {
    if (!QDir().mkpath(store()))
      return {};
    QFile::setPermissions(store(), QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner);
    const auto id = QUuid::createUuid().toString(QUuid::WithoutBraces);
    QFile f(store() + "/" + id);
    if (!f.open(QIODevice::WriteOnly | QIODevice::NewOnly, QFile::ReadOwner | QFile::WriteOwner))
      return {};
    return f.write(raw) == raw.size() && f.flush() && fsync(f.handle()) == 0 ? id : QString();
  }
  // Dossier contenant le fichier, créé au besoin.
  static Fd parentOf(int base, const QString &path, bool create) {
    auto parts = path.split('/');
    parts.removeLast();
    Fd dir = beneath(base, ".", O_RDONLY | O_DIRECTORY);
    for (const auto &part : parts) {
      if (create && mkdirat(dir, QFile::encodeName(part).constData(), 0777) != 0 && errno != EEXIST)
        return Fd();
      Fd next = beneath(dir, part, O_RDONLY | O_DIRECTORY);
      if (next < 0)
        return Fd();
      dir = std::move(next);
    }
    return dir;
  }
  // Remplacement en une seule opération : jamais de fichier à moitié écrit.
  static bool put(int base, const QString &path, const QByteArray &raw, bool exists) {
    const Fd dir = parentOf(base, path, !exists);
    if (dir < 0)
      return false;
    const auto name = QFile::encodeName(path.split('/').last());
    struct stat st {};
    if (exists && (fstatat(dir, name.constData(), &st, AT_SYMLINK_NOFOLLOW) != 0 || !S_ISREG(st.st_mode) ||
                   faccessat(dir, name.constData(), W_OK, 0) != 0))
      return false;
    const QByteArray temp = ".shinka-" + QUuid::createUuid().toByteArray(QUuid::Id128);
    const Fd fd(openat(dir, temp.constData(), O_WRONLY | O_CREAT | O_EXCL | O_CLOEXEC | O_NOFOLLOW, 0666));
    if (fd < 0)
      return false;
    qsizetype done = 0;
    while (done < raw.size()) {
      const auto n = ::write(fd, raw.constData() + done, size_t(raw.size() - done));
      if (n < 0 && errno == EINTR)
        continue;
      if (n <= 0)
        break;
      done += n;
    }
    const bool ok = done == raw.size() && (!exists || fchmod(fd, st.st_mode & 07777) == 0) && fsync(fd) == 0 &&
                    renameat2(dir, temp.constData(), dir, name.constData(), exists ? 0 : RENAME_NOREPLACE) == 0;
    if (!ok)
      unlinkat(dir, temp.constData(), 0);
    return ok;
  }
  // Parcours sans lien symbolique ni fichier caché. visit renvoie false pour arrêter.
  static bool walk(int base, const QString &path, int depth,
                   const std::function<bool(const QString &, bool, qint64)> &visit) {
    const Fd own = beneath(base, path, O_RDONLY | O_DIRECTORY);
    if (own < 0)
      return true;
    DIR *dir = fdopendir(dup(own));
    if (!dir)
      return true;
    std::vector<std::pair<QString, bool>> entries;
    std::vector<qint64> sizes;
    while (const auto *e = readdir(dir)) {
      const auto name = QFile::decodeName(e->d_name);
      struct stat st;
      if (clean(name) != name || name == "." || fstatat(own, e->d_name, &st, AT_SYMLINK_NOFOLLOW) != 0 ||
          (!S_ISREG(st.st_mode) && !S_ISDIR(st.st_mode)))
        continue;
      entries.push_back({name, S_ISDIR(st.st_mode)});
      sizes.push_back(st.st_size);
    }
    closedir(dir);
    std::vector<size_t> order(entries.size());
    for (size_t i = 0; i < order.size(); ++i)
      order[i] = i;
    std::sort(order.begin(), order.end(), [&](size_t a, size_t b) { return entries[a].first.localeAwareCompare(entries[b].first) < 0; });
    for (const auto i : order) {
      const auto full = path == "." ? entries[i].first : path + "/" + entries[i].first;
      if (!visit(full, entries[i].second, sizes[i]))
        return false;
      if (entries[i].second && depth > 0 && !walk(base, full, depth - 1, visit))
        return false;
    }
    return true;
  }
  QVariantMap list(const QString &path) {
    const auto label = "Liste de " + (path == "." ? "ce dossier" : path);
    if (beneath(root, path, O_RDONLY | O_DIRECTORY) < 0)
      return refuse("dossier introuvable", label);
    QStringList rows;
    const bool all = walk(root, path, 0, [&](const QString &name, bool dir, qint64 size) {
      rows << (dir ? name + "/" : name + " (" + QString::number(size) + " octets)");
      return rows.size() < 300;
    });
    return answer(rows.isEmpty() ? "Dossier vide." : rows.join('\n') + (all ? "" : "\n… liste coupée à 300 éléments"), label);
  }
  QVariantMap read(const QString &path, int start, int limit) {
    const auto label = "Lecture de " + path;
    QByteArray raw;
    QString error;
    if (!slurp(root, path, raw, error))
      return refuse(error, label);
    if (!isText(raw))
      return refuse("ce n'est pas un fichier texte", label);
    auto lines = QString::fromUtf8(raw).remove('\r').split('\n');
    if (lines.size() > 1 && lines.last().isEmpty())
      lines.removeLast();
    start = std::max(1, start);
    if (start > lines.size())
      return refuse(QString("le fichier a %1 lignes").arg(lines.size()), label);
    QString out;
    int i = start - 1;
    for (; i < lines.size(); ++i) {
      if (!out.isEmpty() && out.size() + lines[i].size() > limit)
        break;
      // Numéro de ligne en tête : le modèle cite des lignes exactes sans les compter.
      out += (i >= start ? "\n" : "") + QString::number(i + 1) + '\t' + lines[i].left(limit);
    }
    if (i < lines.size())
      out += QString("\n[Suite du fichier : start_line=%1, %2 lignes en tout]").arg(i + 1).arg(lines.size());
    return answer(out.isEmpty() ? "Fichier vide." : out, label);
  }
  QVariantMap search(const QString &query, int limit) {
    const auto label = "Recherche de « " + query.left(60) + " » dans les fichiers";
    if (query.trimmed().isEmpty())
      return refuse("texte à chercher manquant", label);
    QStringList rows;
    qsizetype size = 0;
    QElapsedTimer clock;
    clock.start();
    const bool all = walk(root, ".", 12, [&](const QString &name, bool dir, qint64 bytes) {
      if (name.contains(query, Qt::CaseInsensitive))
        rows << name + (dir ? "/" : "");
      QByteArray raw;
      QString error;
      if (!dir && bytes <= maxFile && slurp(root, name, raw, error) && isText(raw)) {
        const auto lines = QString::fromUtf8(raw).split('\n');
        for (int i = 0; i < lines.size() && rows.size() < 60; ++i)
          if (lines[i].contains(query, Qt::CaseInsensitive)) {
            rows << QString("%1, ligne %2 : %3").arg(name).arg(i + 1).arg(lines[i].simplified().left(200));
            size += rows.last().size();
          }
      }
      return rows.size() < 60 && size < limit && clock.elapsed() < 3000;
    });
    return answer((rows.isEmpty() ? "Aucun résultat." : rows.join('\n')) + (all ? "" : "\n… recherche incomplète, précisez"), label);
  }
  QVariantMap prepare(const QString &path, const QString *content, const QString &old, const QString &next) {
    const auto label = "Modification de " + path;
    if (level < Ask)
      return refuse("écriture non autorisée", label);
    if (path == ".")
      return refuse("nom de fichier manquant", label);
    Plan p;
    p.path = path;
    QString error;
    const Fd fd = beneath(root, path, O_PATH);
    p.exists = fd >= 0;
    if (!p.exists && errno != ENOENT)
      return refuse("chemin refusé", label);
    if (p.exists && !slurp(root, path, p.before, error))
      return refuse(error, label);
    if (p.exists && !isText(p.before))
      return refuse("ce n'est pas un fichier texte", label);
    const bool bom = p.before.startsWith("\xEF\xBB\xBF"), crlf = p.before.contains("\r\n");
    const auto current = QString::fromUtf8(p.before).replace("\r\n", "\n");
    QString text;
    if (content) {
      text = *content;
    } else {
      if (!p.exists)
        return refuse("fichier introuvable", label);
      const auto count = old.isEmpty() ? 0 : current.count(old);
      if (count != 1)
        return refuse(count ? "passage présent plusieurs fois, en donner davantage" : "passage introuvable, relire le fichier", label);
      text = current;
      text.replace(text.indexOf(old), old.size(), next);
    }
    text.replace("\r\n", "\n");
    if (crlf)
      text.replace("\n", "\r\n");
    p.after = (bom ? QByteArray("\xEF\xBB\xBF") : QByteArray()) + text.toUtf8();
    if (p.after.size() > maxFile || p.after.contains('\0'))
      return refuse("contenu refusé", label);
    if (p.exists && p.after == p.before)
      return answer("Le fichier contient déjà ce texte.", label);
    p.ready = true;
    plan = p;
    if (level == Free)
      return apply();
    return {{"ask", true}, {"title", (p.exists ? "Modifier " : "Créer ") + path}, {"diff", diff(current, QString(text).remove('\r'))}};
  }

public:
  // Lignes {kind: "+", "-", " " ou "…", text}, avec trois lignes autour de chaque changement.
  static QVariantList diff(const QString &before, const QString &after) {
    const auto a = before.isEmpty() ? QStringList() : before.split('\n');
    const auto b = after.isEmpty() ? QStringList() : after.split('\n');
    qsizetype head = 0, tail = 0;
    while (head < a.size() && head < b.size() && a[head] == b[head])
      ++head;
    while (tail < a.size() - head && tail < b.size() - head && a[a.size() - 1 - tail] == b[b.size() - 1 - tail])
      ++tail;
    const qsizetype n = a.size() - head - tail, m = b.size() - head - tail;
    std::vector<std::pair<char, QString>> rows;
    for (qsizetype i = 0; i < head; ++i)
      rows.push_back({' ', a[i]});
    if (n * m <= 4000000) {
      std::vector<int> t(size_t((n + 1) * (m + 1)));
      const auto at = [&](qsizetype i, qsizetype j) -> int & { return t[size_t(i * (m + 1) + j)]; };
      for (auto i = n - 1; i >= 0; --i)
        for (auto j = m - 1; j >= 0; --j)
          at(i, j) = a[head + i] == b[head + j] ? at(i + 1, j + 1) + 1 : std::max(at(i + 1, j), at(i, j + 1));
      qsizetype i = 0, j = 0;
      while (i < n || j < m) {
        if (i < n && j < m && a[head + i] == b[head + j]) {
          rows.push_back({' ', a[head + i++]});
          ++j;
        } else if (i < n && (j == m || at(i + 1, j) >= at(i, j + 1)))
          rows.push_back({'-', a[head + i++]});
        else
          rows.push_back({'+', b[head + j++]});
      }
    } else {
      for (qsizetype i = 0; i < n; ++i)
        rows.push_back({'-', a[head + i]});
      for (qsizetype j = 0; j < m; ++j)
        rows.push_back({'+', b[head + j]});
    }
    for (qsizetype i = a.size() - tail; i < a.size(); ++i)
      rows.push_back({' ', a[i]});
    std::vector<bool> near(rows.size());
    for (size_t i = 0; i < rows.size(); ++i)
      if (rows[i].first != ' ')
        for (size_t k = i > 3 ? i - 3 : 0; k < std::min(rows.size(), i + 4); ++k)
          near[k] = true;
    QVariantList out;
    bool gap = false;
    for (size_t i = 0; i < rows.size(); ++i) {
      if (near[i])
        out << QVariantMap{{"kind", QString(QChar(rows[i].first))}, {"text", rows[i].second}};
      else if (!gap)
        out << QVariantMap{{"kind", "…"}, {"text", ""}};
      gap = !near[i];
    }
    return out;
  }
  // Message d'erreur, vide si le dossier est accepté. Dossier vide : accès retiré.
  QString open(const QString &path, int wanted) {
    plan = {};
    level = None;
    root = Fd();
    folder.clear();
    if (path.isEmpty())
      return {};
    const auto real = QFileInfo(path).canonicalFilePath();
    if (real.isEmpty() || !QFileInfo(real).isDir())
      return "Dossier introuvable : " + path;
    const auto home = QDir(QDir::homePath()).canonicalPath();
    if (real == "/" || home == real || home.startsWith(real + "/"))
      return "Dossier trop large : choisissez un dossier précis.";
    for (const auto &part : real.split('/', Qt::SkipEmptyParts))
      if (part.startsWith('.'))
        return "Les dossiers cachés ne sont pas autorisés.";
    Fd fd(::open(QFile::encodeName(real).constData(), O_RDONLY | O_DIRECTORY | O_CLOEXEC | O_NOFOLLOW));
    if (fd < 0)
      return "Dossier inaccessible : " + path;
    root = std::move(fd);
    folder = real;
    level = std::clamp(wanted, int(Read), int(Free));
    return {};
  }
  void setLevel(int wanted) {
    if (root >= 0)
      level = std::clamp(wanted, int(Read), int(Free));
  }
  int access() const { return level; }
  QString path() const { return folder; }
  void drop() { plan = {}; }

  static QJsonObject tool(const char *name, const char *text, const QJsonObject &properties, const QStringList &required) {
    return {{"type", "function"},
            {"function", QJsonObject{{"name", name},
                                     {"description", text},
                                     {"parameters", QJsonObject{{"type", "object"},
                                                                {"properties", properties},
                                                                {"required", QJsonArray::fromStringList(required)}}}}}};
  }
  static QJsonObject arg(const char *type, const char *text) { return {{"type", type}, {"description", text}}; }
  QJsonArray tools() const {
    QJsonArray list;
    if (level == None)
      return list;
    const auto path = arg("string", "Chemin relatif au dossier, par exemple notes/courses.txt");
    list << tool("list_files", "Lister le contenu d'un dossier, sur un seul niveau. Pour trouver un fichier ou un mot, search_files est plus direct.", {{"path", arg("string", "Chemin relatif, « . » pour le dossier entier")}}, {"path"})
         << tool("read_file", "Lire un fichier texte. Chaque ligne commence par son numéro suivi d'une tabulation. "
                                      "Un long fichier est renvoyé par parties ; la fin du résultat indique alors le start_line de la partie suivante.", {{"path", path}, {"start_line", arg("integer", "Première ligne à lire, 1 par défaut")}}, {"path"})
         << tool("search_files", "Chercher un mot ou une expression exacte, sans tenir compte de la casse, dans les noms et le contenu des fichiers. "
                                         "Donne le fichier et le numéro de ligne de chaque occurrence.", {{"text", arg("string", "Texte à chercher")}}, {"text"});
    if (level >= Ask)
      list << tool("write_file", "Créer un fichier texte ou remplacer tout son contenu.", {{"path", path}, {"content", arg("string", "Contenu complet du fichier")}}, {"path", "content"})
           << tool("replace_text", "Remplacer un passage d'un fichier existant, à préférer pour une petite modification. Lire le fichier avant.",
                   {{"path", path}, {"old_text", arg("string", "Passage exact à remplacer, présent une seule fois")}, {"new_text", arg("string", "Nouveau passage")}},
                   {"path", "old_text", "new_text"});
    return list;
  }
  bool owns(const QString &name) const {
    return QStringList{"list_files", "read_file", "search_files", "write_file", "replace_text"}.contains(name);
  }
  QVariantMap call(const QString &name, const QJsonObject &args, int limit) {
    plan = {};
    if (level == None || root < 0)
      return refuse("aucun dossier autorisé", "Fichiers");
    limit = std::max(1000, limit);
    if (name == "search_files")
      return search(args["text"].toString(), limit);
    const auto path = clean(args["path"].toString());
    if (path.isEmpty())
      return refuse("chemin refusé, il doit rester dans le dossier", "Fichier " + args["path"].toString().left(80).simplified());
    if (name == "list_files")
      return list(path);
    if (name == "read_file")
      return read(path, args["start_line"].toInt(1), limit);
    if (name == "write_file") {
      if (!args["content"].isString())
        return refuse("contenu manquant", "Modification de " + path);
      const auto content = args["content"].toString();
      return prepare(path, &content, {}, {});
    }
    return prepare(path, nullptr, args["old_text"].toString().replace("\r\n", "\n"), args["new_text"].toString());
  }
  // Applique exactement la modification montrée, si le fichier n'a pas changé entre-temps.
  QVariantMap apply() {
    const Plan p = plan;
    plan = {};
    const auto label = (p.exists ? "Modification de " : "Création de ") + p.path;
    if (!p.ready || level < Ask)
      return refuse("écriture non autorisée", label);
    QByteArray now;
    QString error;
    const bool readable = slurp(root, p.path, now, error);
    if (p.exists ? !readable || now != p.before : beneath(root, p.path, O_PATH) >= 0)
      return refuse("le fichier a changé entre-temps", label);
    QString backup;
    if (p.exists && (backup = keep(p.before)).isEmpty())
      return refuse("copie de sécurité impossible, rien n'a été modifié", label);
    if (!put(root, p.path, p.after, p.exists))
      return refuse("écriture impossible", label);
    return answer(p.exists ? "Fichier modifié." : "Fichier créé.", label,
                  {{"folder", folder}, {"path", p.path}, {"backup", backup}, {"sum", QString::fromLatin1(sum(p.after))}});
  }
  // Annule une écriture. Vide si c'est fait ; refusé si le fichier a été modifié depuis.
  static QString undo(const QVariantMap &data) {
    const auto path = clean(data["path"].toString());
    const auto backup = data["backup"].toString();
    if (path.isEmpty() || path == "." || (!backup.isEmpty() && QUuid(backup).isNull()))
      return "Annulation impossible.";
    const Fd base(::open(QFile::encodeName(data["folder"].toString()).constData(), O_RDONLY | O_DIRECTORY | O_CLOEXEC | O_NOFOLLOW));
    QByteArray now;
    QString error;
    if (base < 0 || !slurp(base, path, now, error))
      return "Annulation impossible : " + (error.isEmpty() ? QString("dossier introuvable") : error) + ".";
    if (QString::fromLatin1(sum(now)) != data["sum"].toString())
      return "Annulation impossible : le fichier a été modifié depuis.";
    if (backup.isEmpty())
      return QFile::moveToTrash(data["folder"].toString() + "/" + path) ? QString() : "Annulation impossible : corbeille indisponible.";
    QFile f(store() + "/" + QUuid(backup).toString(QUuid::WithoutBraces));
    if (!f.open(QIODevice::ReadOnly))
      return "Annulation impossible : copie de sécurité introuvable.";
    return put(base, path, f.readAll(), true) ? QString() : "Annulation impossible : écriture refusée.";
  }
};
