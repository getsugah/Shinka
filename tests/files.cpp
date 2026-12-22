// bash tests/files.sh : accès du modèle au dossier choisi.
#include "../ui/files.h"
#include <QCoreApplication>
#include <QFileInfo>
#include <cstdio>
#define CHECK(x) do { if (!(x)) { std::fprintf(stderr, "échec ligne %d : %s\n", __LINE__, #x); return 1; } } while (0)
static QByteArray cat(const QString &p) { QFile f(p); return f.open(QIODevice::ReadOnly) ? f.readAll() : QByteArray("absent"); }
static void make(const QString &p, const QByteArray &d) { QFile f(p); if (f.open(QIODevice::WriteOnly)) f.write(d); }
int main(int argc, char **argv) {
  QCoreApplication app(argc, argv);
  const QString home = QDir::homePath(), dir = home + "/Notes";
  QDir().mkpath(dir + "/sous/.cache"); QDir().mkpath(home + "/.ssh"); QDir().mkpath(home + "/Notes2");
  make(home + "/secret.txt", "secret"); make(home + "/Notes2/x.txt", "secret");
  make(dir + "/a.txt", "un\ndeux\ntrois\n"); make(dir + "/win.txt", "un\r\ndeux\r\n");
  make(dir + "/.env", "secret"); make(dir + "/image.png", QByteArray("\x89PNG\0\1", 6)); make(dir + "/sous/b.txt", "Deux fois\n");
  QFile::link(home + "/secret.txt", dir + "/lien.txt"); QFile::link(home, dir + "/maison");
  mkfifo(QFile::encodeName(dir + "/tube").constData(), 0600);
  Files f;
  const auto call = [&](const char *n, QJsonObject a, int limit = 5000) { return f.call(n, a, limit); };
  const auto result = [&](const char *n, QJsonObject a) { return call(n, a)["result"].toString(); };
  CHECK(result("read_file", {{"path", "a.txt"}}).startsWith("Erreur") && f.tools().isEmpty());
  // Dossiers refusés.
  for (const auto &bad : {QString("/"), QFileInfo(home).path(), home, home + "/.ssh", home + "/absent", home + "/Notes/maison"})
    CHECK(!f.open(bad, Files::Free).isEmpty() && f.access() == Files::None);
  CHECK(f.open(dir, Files::Read).isEmpty() && f.tools().size() == 3);
  CHECK(result("read_file", {{"path", "a.txt"}}) == "1\tun\n2\tdeux\n3\ttrois" && result("read_file", {{"path", "./a.txt"}, {"start_line", 2}}) == "2\tdeux\n3\ttrois");
  // Aucune sortie du dossier.
  for (const auto &bad : {"../secret.txt", "/etc/passwd", "sous/../../secret.txt", "lien.txt", "maison/secret.txt", ".env", "sous/.cache", "tube", "../Notes2/x.txt", "sous", "image.png", "", "~/secret.txt"})
    CHECK(result("read_file", {{"path", bad}}).startsWith("Erreur"));
  CHECK(result("list_files", {{"path", ".."}}).startsWith("Erreur") && result("list_files", {{"path", "maison"}}).startsWith("Erreur"));
  const auto all = result("list_files", {{"path", "."}});
  CHECK(all.contains("a.txt") && all.contains("sous/") && !all.contains("lien") && !all.contains(".env") && !all.contains("maison"));
  CHECK(result("search_files", {{"text", "deux"}}).contains("sous/b.txt, ligne 1") && result("search_files", {{"text", "secret"}}) == "Aucun résultat.");
  // Lecture seule : rien ne s'écrit, même si le modèle le demande.
  CHECK(result("write_file", {{"path", "a.txt"}, {"content", "x"}}).startsWith("Erreur") && f.apply()["result"].toString().startsWith("Erreur"));
  CHECK(cat(dir + "/a.txt") == "un\ndeux\ntrois\n");
  // Avec accord : rien avant apply, puis exactement ce qui a été montré.
  f.setLevel(Files::Ask);
  auto r = call("replace_text", {{"path", "a.txt"}, {"old_text", "deux"}, {"new_text", "2"}});
  CHECK(r["ask"].toBool() && r["diff"].toList().size() == 5 && cat(dir + "/a.txt").contains("deux"));
  const auto applied = f.apply();
  CHECK(cat(dir + "/a.txt") == "un\n2\ntrois\n" && f.apply()["result"].toString().startsWith("Erreur"));
  CHECK(Files::undo(applied["data"].toMap()).isEmpty() && cat(dir + "/a.txt") == "un\ndeux\ntrois\n");
  // Refus, puis fichier changé pendant l'attente de l'accord.
  CHECK(call("write_file", {{"path", "a.txt"}, {"content", "x"}})["ask"].toBool()); f.drop();
  CHECK(f.apply()["result"].toString().startsWith("Erreur") && cat(dir + "/a.txt").contains("deux"));
  call("write_file", {{"path", "a.txt"}, {"content", "x"}}); make(dir + "/a.txt", "autre");
  CHECK(f.apply()["result"].toString().contains("changé") && cat(dir + "/a.txt") == "autre");
  call("write_file", {{"path", "neuf.txt"}, {"content", "x"}}); make(dir + "/neuf.txt", "autre");
  CHECK(f.apply()["result"].toString().contains("changé") && cat(dir + "/neuf.txt") == "autre");
  // Écriture libre : sous-dossier, fins de ligne, droits, liens et fichiers protégés.
  f.setLevel(Files::Free);
  const auto created = call("write_file", {{"path", "plans/ete.txt"}, {"content", "été"}});
  CHECK(cat(dir + "/plans/ete.txt") == "été");
  QFile::setPermissions(dir + "/win.txt", QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner);
  call("replace_text", {{"path", "win.txt"}, {"old_text", "un\ndeux"}, {"new_text", "un\n2"}});
  CHECK(cat(dir + "/win.txt") == "un\r\n2\r\n" && (QFileInfo(dir + "/win.txt").permissions() & QFile::ExeOwner));
  for (const auto &bad : {"lien.txt", "maison/secret.txt", "../secret.txt", ".bashrc", "sous", "image.png", "tube", "lien.txt/x"})
    CHECK(result("write_file", {{"path", bad}, {"content", "pirate"}}).startsWith("Erreur"));
  QFile::setPermissions(dir + "/a.txt", QFile::ReadOwner);
  CHECK(result("write_file", {{"path", "a.txt"}, {"content", "x"}}).startsWith("Erreur") && cat(dir + "/a.txt") == "autre");
  CHECK(cat(home + "/secret.txt") == "secret" && cat(dir + "/image.png").startsWith("\x89PNG"));
  CHECK(QDir(dir).entryList({".shinka-*"}, QDir::Files | QDir::Hidden).isEmpty());
  // Annulation refusée si le fichier a été repris à la main depuis.
  make(dir + "/plans/ete.txt", "à moi");
  CHECK(!Files::undo(created["data"].toMap()).isEmpty() && cat(dir + "/plans/ete.txt") == "à moi");
  auto forged = created["data"].toMap(); forged["path"] = "../secret.txt";
  CHECK(!Files::undo(forged).isEmpty());
  // Grand fichier lu par morceaux.
  QByteArray big; for (int i = 1; i <= 3000; ++i) big += "ligne " + QByteArray::number(i) + "\n";
  make(dir + "/grand.txt", big);
  CHECK(call("read_file", {{"path", "grand.txt"}}, 1000)["result"].toString().contains("start_line="));
  CHECK(f.open("", 0).isEmpty() && result("read_file", {{"path", "a.txt"}}).startsWith("Erreur"));
  std::puts("files OK");
}
