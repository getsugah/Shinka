// Recherche et lecture de pages pour le modèle. Lecture seule, sans cookie ni compte.
// Une page n'est ouverte que si son adresse vient d'une recherche ou d'un message de l'utilisateur :
// le modèle ne peut pas fabriquer une adresse contenant des données lues ailleurs.
#pragma once
#include "files.h"
#include <QHash>
#include <QHostAddress>
#include <QHostInfo>
#include <QNetworkAccessManager>
#include <QNetworkCookieJar>
#include <QNetworkReply>
#include <QObject>
#include <QPointer>
#include <QRegularExpression>
#include <QSet>
#include <QStringDecoder>
#include <QTextDocumentFragment>
#include <QUrlQuery>

class Web : public QObject {
  Q_OBJECT
  struct NoCookies : QNetworkCookieJar {
    bool setCookiesFromUrl(const QList<QNetworkCookie> &, const QUrl &) override { return false; }
  };
  static constexpr qint64 maxPage = 5 * 1024 * 1024;
  QNetworkAccessManager http;
  QPointer<QNetworkReply> reply;
  QSet<QString> known;
  int turn = 0;

  static QString key(QUrl url) {
    url.setFragment({});
    if (url.path().isEmpty())
      url.setPath("/");
    return url.toString(QUrl::FullyEncoded);
  }
  static QVariantMap answer(const QString &result, const QString &label, const QString &url = {}) {
    return {{"result", result}, {"label", label}, {"data", url.isEmpty() ? QVariantMap() : QVariantMap{{"url", url}}}};
  }
  static QVariantMap refuse(const QString &why, const QString &label) { return answer("Erreur : " + why, label + " : " + why); }

  void get(const QUrl &url, int hops, const QString &label, std::function<void(const QByteArray &, const QString &, const QUrl &)> then) {
    const int mine = turn;
    if ((url.scheme() != "https" && url.scheme() != "http") || url.host().isEmpty() || !url.userInfo().isEmpty() ||
        (url.port() != -1 && url.port() != 80 && url.port() != 443)) {
      emit done(refuse("adresse refusée", label));
      return;
    }
    QHostInfo::lookupHost(url.host(), this, [=, this](const QHostInfo &info) {
      if (mine != turn)
        return;
      const auto found = info.addresses();
      if (found.isEmpty()) {
        emit done(refuse("site introuvable ou pas de connexion", label));
        return;
      }
      if (!std::all_of(found.begin(), found.end(), open)) {
        emit done(refuse("adresse du réseau local refusée", label));
        return;
      }
      QNetworkRequest req(url);
      req.setAttribute(QNetworkRequest::RedirectPolicyAttribute, QNetworkRequest::ManualRedirectPolicy);
      req.setTransferTimeout(20000);
      req.setHeader(QNetworkRequest::UserAgentHeader, "Shinka");
      req.setRawHeader("Accept", "text/html,text/plain;q=0.9");
      req.setRawHeader("Accept-Language", "fr,en;q=0.7");
      auto *r = http.get(req);
      reply = r;
      connect(r, &QNetworkReply::downloadProgress, r, [r](qint64 got, qint64) {
        if (got > maxPage)
          r->abort();
      });
      connect(r, &QNetworkReply::finished, this, [=, this] {
        r->deleteLater();
        if (mine != turn)
          return;
        const auto status = r->attribute(QNetworkRequest::HttpStatusCodeAttribute).toInt();
        const auto target = r->attribute(QNetworkRequest::RedirectionTargetAttribute).toUrl();
        if (!target.isEmpty()) {
          if (hops <= 0)
            emit done(refuse("trop de redirections", label));
          else
            get(url.resolved(target), hops - 1, label, then);
          return;
        }
        if (r->error() != QNetworkReply::NoError) {
          emit done(refuse(status ? QString("le site a répondu %1").arg(status) : "page inaccessible", label));
          return;
        }
        then(r->readAll(), status == 200 ? r->header(QNetworkRequest::ContentTypeHeader).toString().toLower() : QString(), url);
      });
    });
  }

public:
  explicit Web(QObject *parent = nullptr) : QObject(parent) { http.setCookieJar(new NoCookies); }

  // Adresse publique d'Internet : ni cette machine, ni le réseau de la maison.
  static bool open(const QHostAddress &address) {
    bool mapped = false;
    const auto v4 = address.toIPv4Address(&mapped);
    const QHostAddress a = mapped ? QHostAddress(v4) : address;
    if (!a.isGlobal() || a.isMulticast())
      return false;
    static const QList<QPair<QHostAddress, int>> closed{
        QHostAddress::parseSubnet("0.0.0.0/8"),     QHostAddress::parseSubnet("10.0.0.0/8"),
        QHostAddress::parseSubnet("100.64.0.0/10"), QHostAddress::parseSubnet("127.0.0.0/8"),
        QHostAddress::parseSubnet("169.254.0.0/16"), QHostAddress::parseSubnet("172.16.0.0/12"),
        QHostAddress::parseSubnet("192.168.0.0/16"), QHostAddress::parseSubnet("198.18.0.0/15"),
        QHostAddress::parseSubnet("240.0.0.0/4"),   QHostAddress::parseSubnet("fc00::/7"),
        QHostAddress::parseSubnet("fe80::/10"),     QHostAddress::parseSubnet("64:ff9b::/96")};
    return std::none_of(closed.begin(), closed.end(), [&](const auto &net) { return a.isInSubnet(net); });
  }
  static QString entities(const QString &text) {
    static const QRegularExpression one("&(#[0-9]{1,7}|#[xX][0-9a-fA-F]{1,6}|[a-zA-Z][a-zA-Z0-9]{1,30});");
    QHash<QString, QString> seen;
    QString out;
    qsizetype last = 0;
    for (auto it = one.globalMatch(text); it.hasNext();) {
      const auto m = it.next();
      const auto name = m.captured();
      if (!seen.contains(name))
        seen[name] = name == "&nbsp;" || name == "&#160;" ? " " : name == "&lt;" ? "<" : QTextDocumentFragment::fromHtml(name).toPlainText();
      out += QStringView(text).mid(last, m.capturedStart() - last);
      out += seen[name];
      last = m.capturedEnd();
    }
    return out + text.mid(last);
  }
  // Texte lisible d'une page : sans scripts, menus ni pied de page.
  static QString text(const QString &html) {
    static const QSet<QString> skip{"script", "style", "noscript", "svg", "nav", "footer", "aside", "form", "template", "iframe", "select", "button", "head"};
    static const QSet<QString> block{"p", "div", "br", "li", "ul", "ol", "tr", "table", "section", "article", "main", "header",
                                     "h1", "h2", "h3", "h4", "h5", "h6", "blockquote", "pre", "dt", "dd", "figcaption", "hr"};
    QString out, hidden;
    int depth = 0;
    for (qsizetype i = 0; i < html.size();) {
      const auto open = html.indexOf('<', i);
      if (!depth)
        out += QStringView(html).mid(i, (open < 0 ? html.size() : open) - i);
      if (open < 0)
        break;
      if (QStringView(html).mid(open, 4) == u"<!--") {
        const auto end = html.indexOf("-->", open + 4);
        i = end < 0 ? html.size() : end + 3;
        continue;
      }
      auto n = open + 1;
      const bool closing = n < html.size() && html[n] == '/';
      n += closing;
      const auto from = n;
      while (n < html.size() && html[n].isLetterOrNumber())
        ++n;
      const auto name = html.mid(from, n - from).toLower();
      if (name.isEmpty() && n < html.size() && html[n] != '!' && html[n] != '?') {
        if (!depth)
          out += '<';
        i = open + 1;
        continue;
      }
      QChar quote;
      while (n < html.size() && (!quote.isNull() || html[n] != '>')) {
        if (quote.isNull() ? html[n] == '"' || html[n] == '\'' : html[n] == quote)
          quote = quote.isNull() ? html[n] : QChar();
        ++n;
      }
      i = n + 1;
      if (depth) {
        if (name == hidden)
          depth += closing ? -1 : 1;
      } else if (!closing && skip.contains(name) && (n == 0 || html[n - 1] != '/')) {
        hidden = name;
        depth = 1;
        if (name == "script" || name == "style") {
          const auto end = html.indexOf("</" + name, i, Qt::CaseInsensitive);
          i = end < 0 ? html.size() : end;
        }
      } else if (block.contains(name))
        out += name == "li" && !closing ? "\n- " : "\n";
      else if (name == "td" || name == "th")
        out += ' ';
    }
    QStringList lines;
    for (const auto &line : entities(out).split('\n'))
      if (const auto s = line.simplified(); !s.isEmpty() && s != "-")
        lines << s;
    return lines.join('\n');
  }
  struct Hit {
    QString title, url, snippet;
  };
  static QList<Hit> hits(const QString &html) {
    static const QRegularExpression link("<a[^>]*class=\"result__a\"[^>]*href=\"([^\"]+)\"[^>]*>(.*?)</a>", QRegularExpression::DotMatchesEverythingOption);
    static const QRegularExpression about("class=\"result__snippet\"[^>]*>(.*?)</a>", QRegularExpression::DotMatchesEverythingOption);
    QList<Hit> out;
    QList<QRegularExpressionMatch> all;
    for (auto it = link.globalMatch(html); it.hasNext();)
      all << it.next();
    for (int i = 0; i < all.size() && out.size() < 8; ++i) {
      const QUrl raw(QString(all[i].captured(1)).replace("&amp;", "&"));
      const auto inner = QUrlQuery(raw).queryItemValue("uddg", QUrl::FullyDecoded);
      const QUrl url(inner.isEmpty() ? raw.toString() : inner);
      if ((url.scheme() != "https" && url.scheme() != "http") || url.host().endsWith("duckduckgo.com"))
        continue;
      const auto from = all[i].capturedEnd();
      const auto part = html.mid(from, (i + 1 < all.size() ? all[i + 1].capturedStart() : html.size()) - from);
      out << Hit{text(all[i].captured(2)).simplified(), key(url), text(about.match(part).captured(1)).simplified()};
    }
    return out;
  }
  // Adresses écrites par l'utilisateur.
  void allow(const QString &message) {
    static const QRegularExpression address("https?://[^\\s<>\"'»)]+");
    for (auto it = address.globalMatch(message); it.hasNext();) {
      auto url = it.next().captured();
      while (url.endsWith('.') || url.endsWith(',') || url.endsWith(';') || url.endsWith(':') || url.endsWith('!') || url.endsWith('?'))
        url.chop(1);
      known << key(QUrl(url));
    }
  }
  bool allowed(const QString &url) const { return known.contains(key(QUrl(url.trimmed()))); }
  void forget() { known.clear(); }
  void stop() {
    ++turn;
    if (reply)
      reply->abort();
  }
  static bool owns(const QString &name) { return name == "web_search" || name == "read_page"; }
  static QJsonArray tools() {
    auto period = Files::arg("string", "Limiter aux pages récentes, utile pour l'actualité");
    period["enum"] = QJsonArray{"day", "week", "month", "year"};
    return {Files::tool("web_search", "Chercher sur Internet. Renvoie des titres, des adresses et des extraits.",
                        {{"query", Files::arg("string", "Quelques mots-clés")}, {"period", period}}, {"query"}),
            Files::tool("read_page", "Lire une page trouvée par web_search ou donnée par l'utilisateur. Une longue page est renvoyée par parties ; "
                                     "la fin du résultat indique alors le start de la partie suivante.",
                        {{"url", Files::arg("string", "Adresse exacte de la page")}, {"start", Files::arg("integer", "Position de départ pour lire la suite")}}, {"url"})};
  }
  // La réponse arrive par done.
  void call(const QString &name, const QJsonObject &args, int limit) {
    ++turn;
    limit = std::max(1000, limit);
    if (name == "web_search") {
      const auto query = args["query"].toString().simplified().left(200);
      const auto label = "Recherche : " + query;
      if (query.isEmpty()) {
        emit done(refuse("recherche vide", label));
        return;
      }
      QUrl url("https://html.duckduckgo.com/html/");
      QUrlQuery q;
      q.addQueryItem("q", QString::fromLatin1(QUrl::toPercentEncoding(query)));
      q.addQueryItem("kl", "fr-fr");
      const auto period = args["period"].toString();
      if (QStringList{"day", "week", "month", "year"}.contains(period))
        q.addQueryItem("df", period.left(1));
      url.setQuery(q);
      get(url, 2, label, [=, this](const QByteArray &raw, const QString &type, const QUrl &) {
        const auto html = QString::fromUtf8(raw);
        const auto list = hits(html);
        if (type.isEmpty() || (list.isEmpty() && html.contains("anomaly"))) {
          emit done(refuse("DuckDuckGo refuse les recherches pour le moment, réessayer plus tard", label));
          return;
        }
        QStringList rows;
        for (const auto &hit : list) {
          const auto row = QString("%1\n%2\n%3").arg(hit.title, hit.url, hit.snippet);
          if (!rows.isEmpty() && rows.join("\n\n").size() + row.size() > limit)
            break;
          known << hit.url;
          rows << row;
        }
        emit done(answer(rows.isEmpty() ? "Aucun résultat." : rows.join("\n\n"), label));
      });
      return;
    }
    const QUrl url(args["url"].toString().trimmed());
    const auto label = "Page " + url.host().left(100);
    if (!allowed(url.toString())) {
      emit done(refuse("adresse non issue d'une recherche, utiliser web_search", label));
      return;
    }
    const auto start = std::max(0, args["start"].toInt());
    get(url, 5, label, [=, this](const QByteArray &raw, const QString &type, const QUrl &last) {
      const bool html = type.contains("html");
      if (!html && !type.startsWith("text/")) {
        emit done(refuse("ce format de page n'est pas pris en charge", label));
        return;
      }
      static const QRegularExpression charset("charset=\"?([a-z0-9_-]+)");
      QStringDecoder decoder(charset.match(type).captured(1).toLatin1().constData());
      if (!decoder.isValid())
        decoder = html ? QStringDecoder::decoderForHtml(raw) : QStringDecoder(QStringDecoder::Utf8);
      QString page = decoder.decode(raw);
      if (html)
        page = text(page);
      if (page.size() <= start) {
        emit done(refuse(page.isEmpty() ? "page sans texte lisible" : "fin de la page", label));
        return;
      }
      auto part = page.mid(start, limit);
      if (start + limit < page.size())
        part += QString("\n[Suite de la page : start=%1]").arg(start + limit);
      emit done(answer(part, "Page " + last.host(), last.toString(QUrl::FullyEncoded)));
    });
  }
signals:
  void done(QVariantMap answer);
};
