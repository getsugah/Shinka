// bash tests/discussions.sh
#include "../ui/discussions.h"
#include <QCoreApplication>
#include <QThread>
#include <cstdio>
#define CHECK(x) do { if (!(x)) { std::fprintf(stderr, "échec ligne %d : %s\n", __LINE__, #x); return 1; } } while (0)
int main(int argc, char **argv) {
  QCoreApplication app(argc, argv);
  Discussions d;
  CHECK(d.list("").isEmpty());
  const auto a = d.save("", "Recette", "Gemma", R"([{"role":"user","text":"Une recette de crêpes ?","thought":""},{"role":"assistant","text":"Farine, œufs et lait. Laisser reposer la pâte une heure.","thought":"secret"}])");
  CHECK(!a.isEmpty());
  QThread::msleep(5);
  const auto b = d.save("", "Ciel", "Qwen", R"([{"role":"user","text":"Pourquoi le ciel est bleu ?","thought":""}])");
  CHECK(d.list("").size() == 2 && d.list("")[0].toMap()["id"] == b);
  // Accents, casse, plusieurs mots répartis, bon message, réflexion exclue.
  CHECK(d.list("CREPES").size() == 1 && d.list("crepes")[0].toMap()["match"] == 0);
  const auto hit = d.list("pate reposer")[0].toMap();
  CHECK(hit["id"] == a && hit["match"] == 1 && hit["snippet"].toString().contains("reposer la pâte"));
  CHECK(d.list("recette farine").size() == 1 && d.list("farine bleu").isEmpty() && d.list("secret").isEmpty());
  QThread::msleep(5);
  // Reprise : même fichier, remontée en tête, contenu relu par une autre instance.
  CHECK(d.save(a, "Recette", "Qwen", R"([{"role":"user","text":"Autre","thought":""}])") == a);
  Discussions other;
  CHECK(other.list("").size() == 2 && other.list("")[0].toMap()["id"] == a);
  CHECK(other.load(a)["messages"].toList().size() == 1 && d.list("crepes").isEmpty());
  // Un identifiant ne peut pas désigner un autre fichier.
  CHECK(d.save("../../x", "", "", "[]").isEmpty() && !d.remove("../../benchmarks") && d.load("../x").isEmpty());
  // Dossier ouvert au modèle : l'écriture libre n'est jamais reprise toute seule.
  CHECK(d.save(a, "Recette", "Qwen", "[]", "/tmp/Notes", 3) == a && d.load(a)["folder"] == "/tmp/Notes" && d.load(a)["access"] == 2);
  CHECK(d.load(a)["tool_budget"] == 20);
  CHECK(d.save(a, "Recette", "Qwen", "[]", {}, 0, 100) == a);
  CHECK(other.load(a)["tool_budget"] == 100);
  CHECK(d.save(a, "Recette", "Qwen", "[]") == a && d.load(a)["tool_budget"] == 100);
  CHECK(d.remove(b) && d.list("").size() == 1);
  const QFileInfo info(QStandardPaths::writableLocation(QStandardPaths::GenericDataLocation) + "/shinka/discussions/" + a + ".json");
  CHECK(info.exists() && !(info.permissions() & (QFile::ReadGroup | QFile::ReadOther)));
  std::puts("discussions OK");
}
