// bash tests/web.sh [--live] : extraction, adresses autorisées et, avec --live, vraie recherche.
#include "../ui/web.h"
#include <QEventLoop>
#include <QGuiApplication>
#include <cstdio>
#define CHECK(x) do { if (!(x)) { std::fprintf(stderr, "échec ligne %d : %s\n", __LINE__, #x); return 1; } } while (0)
int main(int argc, char **argv) {
  QGuiApplication app(argc, argv);
  for (const auto &a : {"127.0.0.1", "10.1.2.3", "192.168.1.78", "172.20.0.1", "169.254.1.1", "100.64.0.1", "0.0.0.0", "::1", "fe80::1", "fd00::1", "::ffff:192.168.1.1", "224.0.0.1"})
    CHECK(!Web::open(QHostAddress(QString(a))));
  for (const auto &a : {"1.1.1.1", "172.32.0.1", "2606:4700::1111"})
    CHECK(Web::open(QHostAddress(QString(a))));
  CHECK(Web::text("<head><title>t</title></head><nav>menu</nav><h1>L&#39;&eacute;t&eacute;</h1><script>if(a<b){'</p>'}</script><p title='a>b'>2 &lt; 3 &amp;&nbsp;<b>gras</b></p><!-- x --><ul><li>un<li>deux</ul>") == "L'été\n2 < 3 & gras\n- un\n- deux");
  const auto hits = Web::hits(R"(<a rel="nofollow" class="result__a" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fexemple.fr%2Fa%3Fb%3D1&amp;rut=1">Un <b>titre</b></a><a class="result__snippet" href="x">Un <b>extrait</b></a><a class="result__a" href="//duckduckgo.com/y.js?ad=1">Pub</a>)");
  CHECK(hits.size() == 1 && hits[0].url == "https://exemple.fr/a?b=1" && hits[0].title == "Un titre" && hits[0].snippet == "Un extrait");
  Web web;
  QVariantMap got;
  QEventLoop loop;
  QObject::connect(&web, &Web::done, [&](const QVariantMap &r) { got = r; loop.quit(); });
  const auto call = [&](const char *n, QJsonObject a) { got.clear(); web.call(n, a, 4000); if (got.isEmpty()) loop.exec(); return got["result"].toString(); };
  // Adresse inventée par le modèle, puis adresse donnée par l'utilisateur mais locale.
  CHECK(call("read_page", {{"url", "https://exemple.fr/?d=secret"}}).startsWith("Erreur"));
  web.allow("Regarde http://127.0.0.1:80/admin, et https://exemple.fr/page.");
  CHECK(web.allowed("https://exemple.fr/page") && !web.allowed("https://exemple.fr/page?d=secret") && !web.allowed("https://exemple.fr/"));
  CHECK(call("read_page", {{"url", "http://127.0.0.1:80/admin"}}).contains("réseau local"));
  if (app.arguments().contains("--live")) {
    const auto list = call("web_search", {{"query", "noyau linux actualité"}, {"period", "month"}});
    std::printf("%s\n----\n", qPrintable(list.left(1200)));
    CHECK(list.contains("https://"));
    const auto url = list.split('\n')[1];
    std::printf("%s\n----\n%s\n", qPrintable(url), qPrintable(call("read_page", {{"url", url}}).left(1500)));
  }
  std::puts("web OK");
}
