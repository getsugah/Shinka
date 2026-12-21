#pragma once
#include <QBuffer>
#include <QFile>
#include <QHttpServer>
#include <QNetworkInterface>
#include <QPainter>
#include <QSvgRenderer>
#include <QTcpServer>
#include <functional>
#include <memory>
#include <qrencode.h>

class LocalWeb {
  using Response = QHttpServerResponse;
  using Status = QHttpServerResponder::StatusCode;
  using Request = QHttpServerRequest;
  std::unique_ptr<QHttpServer> server;

  static bool privateAddress(const QHostAddress &ip) {
    return ip.isLoopback() || ip.isLinkLocal() ||
      ip.isInSubnet(QHostAddress("10.0.0.0"),8) ||
      ip.isInSubnet(QHostAddress("172.16.0.0"),12) ||
      ip.isInSubnet(QHostAddress("192.168.0.0"),16) ||
      ip.isInSubnet(QHostAddress("fc00::"),7);
  }
  static QByteArray authority(const QHostAddress &ip, quint16 port) {
    QUrl url;
    url.setScheme("http");
    url.setHost(ip.toString());
    url.setPort(port);
    return url.authority(QUrl::FullyEncoded).toLatin1();
  }
  static bool allowed(const Request &r, quint16 port) {
    const auto host = r.value("host").toLower();
    const auto suffix = ":" + QByteArray::number(port);
    const bool direct = host == authority(r.localAddress(),port).toLower()
      || (r.localAddress().isLoopback() && host == "localhost"+suffix);
    const auto origin = r.value("origin");
    return privateAddress(r.remoteAddress()) && direct &&
      (origin.isEmpty() || origin == "http://"+host) &&
      r.value("sec-fetch-site") != "cross-site";
  }
  static QHttpHeaders headers(const QByteArray &type) {
    QHttpHeaders h;
    h.append("content-type",type);
    h.append("cache-control","no-store");
    h.append("x-content-type-options","nosniff");
    h.append("referrer-policy","no-referrer");
    h.append("content-security-policy","default-src 'self'; frame-ancestors 'none'; base-uri 'none'; object-src 'none'; form-action 'self'");
    return h;
  }
public:
  using Reply = std::function<void(const Request &, QHttpServerResponder &&)>;
  static void json(QHttpServerResponder &r,const QJsonObject &v, Status status=Status::Ok) {
    r.write(QJsonDocument(v).toJson(QJsonDocument::Compact),headers("application/json"),status);
  }
  static void error(QHttpServerResponder &r,const QString &message, Status status=Status::BadRequest) {
    json(r,{{"error",message}},status);
  }
  static void begin(QHttpServerResponder &r) {
    r.writeBeginChunked(headers("application/x-ndjson; charset=utf-8"),Status::Ok);
  }
  static QString qr(const QString &url) {
    const auto utf8=url.toUtf8();
    std::unique_ptr<QRcode,decltype(&QRcode_free)> code(QRcode_encodeString8bit(utf8,0,QR_ECLEVEL_M), QRcode_free);
    if (!code) return {};
    constexpr int scale=5, quiet=4;
    const auto size=(code->width+2*quiet)*scale;
    QImage img(size,size,QImage::Format_RGB32);
    img.fill(Qt::white);
    QPainter painter(&img);
    for (int y=0;y<code->width;++y)
      for (int x=0;x<code->width;++x)
        if (code->data[y*code->width+x]&1)
          painter.fillRect((x+quiet)*scale,(y+quiet)*scale,scale,scale,Qt::black);
    painter.end();
    QBuffer bytes;
    bytes.open(QIODevice::WriteOnly);
    return img.save(&bytes,"PNG") ? "data:image/png;base64,"+QString::fromLatin1(bytes.data().toBase64()) : QString();
  }
  static QStringList addresses(const QHostAddress &bind,quint16 port) {
    const bool all=bind==QHostAddress::AnyIPv4 || bind==QHostAddress::AnyIPv6;
    auto addrs=all ? QNetworkInterface::allAddresses() : QList<QHostAddress>{bind};
    QStringList out;
    for (const auto &ip:addrs)
      if (privateAddress(ip) && !ip.isLinkLocal() &&
          (bind!=QHostAddress::AnyIPv4 || ip.protocol()==QAbstractSocket::IPv4Protocol)) {
        const auto url="http://"+QString::fromLatin1(authority(ip,port))+"/";
        if (ip.isLoopback()) out.append(url); else out.prepend(url);
      }
    out.removeDuplicates();
    return out;
  }
  QString start(const QHostAddress &ip,quint16 port,Reply api) {
    if (server) return "Le serveur web écoute déjà.";
    if (!privateAddress(ip) && ip!=QHostAddress::AnyIPv4 && ip!=QHostAddress::AnyIPv6)
      return "Choisissez une adresse IP privée, de boucle locale, 0.0.0.0 ou ::.";
    auto http=std::make_unique<QHttpServer>();
    auto tcp=std::make_unique<QTcpServer>();
    if (!tcp->listen(ip,port)) return tcp->errorString();
    if (!http->bind(tcp.get())) return "Impossible d’associer le port au serveur web.";
    tcp.release()->setParent(http.get());
    const auto asset=[port](const QString &file,const QByteArray &type,const Request &req,QHttpServerResponder &reply) {
      if (!allowed(req,port)) { error(reply,"Adresse ou origine refusée.",Status::Forbidden); return; }
      QFile f(":/shinka-web/"+file);
      if (!f.open(QIODevice::ReadOnly)) { error(reply,"Ressource indisponible.",Status::NotFound); return; }
      reply.write(f.readAll(),headers(type));
    };
    const auto mount=[&](const QString &path,const QString &file,const QByteArray &type) {
      http->route(path,Request::Method::Get,[=](const Request &req,QHttpServerResponder &r) { asset(file,type,req,r); });
    };
    mount("/","index.html","text/html; charset=utf-8");
    mount("/app.css","app.css","text/css");
    mount("/app.js","app.js","text/javascript");
    mount("/manifest.webmanifest","manifest.json","application/manifest+json");
    mount("/icon.svg","icon.svg","image/svg+xml");
    http->route("/icon.png",Request::Method::Get,[port](const Request &req,QHttpServerResponder &r) {
      if (!allowed(req,port)) {error(r,"Adresse refusée.",Status::Forbidden);return;}
      QSvgRenderer svg(QStringLiteral(":/shinka-web/icon.svg"));
      if (!svg.isValid()) {error(r,"Icône indisponible.",Status::NotFound);return;}
      QImage image(180,180,QImage::Format_ARGB32_Premultiplied);
      image.fill(Qt::transparent);
      QPainter painter(&image);
      svg.render(&painter);
      painter.end();
      QBuffer bytes;
      bytes.open(QIODevice::WriteOnly);
      if (!image.save(&bytes,"PNG")) {error(r,"Icône indisponible.",Status::NotFound);return;}
      r.write(bytes.data(),headers("image/png"));
    });
    http->route("/web-api",Request::Method::Get|Request::Method::Post,
        [port,api=std::move(api)](const Request &req,QHttpServerResponder &r){
      if (!allowed(req,port) || req.value("x-shinka-web")!="1") {
        error(r,"Adresse ou origine refusée.",Status::Forbidden); return;
      }
      if (req.body().size()>65536) {error(r,"Requête trop longue.",Status::PayloadTooLarge);return;}
      api(req,std::move(r));
    });
    server=std::move(http);
    return {};
  }
  void stop() { server.reset(); }
};
