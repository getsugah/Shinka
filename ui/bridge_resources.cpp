#include "bridge.h"
#include <QDir>
#include <QFile>
#include <QHash>

QVariantMap Bridge::shiko() const { return resident.info(); }

bool Bridge::startShiko(QString path,int threads,int context,int batch,QString cache) {
  if (task.state()!=QProcess::NotRunning || server.state()==QProcess::Starting) return false;
  resident.start(cli(),path,threads,context,batch,cache);
  return true;
}

void Bridge::stopShiko() { resident.stop(); }

void Bridge::cancelShikoTest() { resident.cancel(); }

bool Bridge::testShiko(QString prompt) {
  if (action=="optimize" && task.state()!=QProcess::NotRunning) return false;
  resident.ask(std::move(prompt));
  return true;
}

QVariantMap Bridge::shikoResources() {
  auto out=resources();
  double ram=0, vram=0;
  if (const auto pid=resident.pid(); pid>0)
    for (const auto child : children(pid)) {
      const auto [v,r]=footprint(child);
      vram+=v;ram+=r;
    }
  out["residentRam"]=ram;out["residentVram"]=vram;
  out["principalSpeed"]=ownsServer ? principalSpeed : QVariant();
  return out;
}

QVariantMap Bridge::resources() {
  const auto number = [](const QString &path) {
    QFile f(path);
    return f.open(QIODevice::ReadOnly) ? f.readAll().trimmed().toDouble() : 0.0;
  };
  QVariantMap out{{"vram", 0.0}, {"vramUsed", 0.0}, {"heat", 0.0}, {"ram", 0.0}, {"ramUsed", 0.0},
                  {"junction", 0.0}, {"memory", 0.0}, {"modelVram", 0.0}, {"modelRam", 0.0}};
  for (const auto &card : QDir("/sys/class/drm").entryList({"card?", "card??"}, QDir::Dirs)) {
    const QString dir = "/sys/class/drm/" + card + "/device/";
    const auto total = number(dir + "mem_info_vram_total");
    if (total <= out["vram"].toDouble())
      continue;
    out["vram"] = total;
    out["vramUsed"] = number(dir + "mem_info_vram_used");
    for (const char *key : {"heat", "junction", "memory"})
      out[key] = 0.0;
    for (const auto &sensor : QDir(dir + "hwmon").entryList(QDir::Dirs | QDir::NoDotAndDotDot))
      for (int i = 1; i <= 3; ++i) {
        const QString temp = dir + "hwmon/" + sensor + "/temp" + QString::number(i);
        QFile label(temp + "_label");
        const auto name = label.open(QIODevice::ReadOnly) ? label.readAll().trimmed() : QByteArray();
        const char *key = name == "junction" ? "junction" : name == "mem" ? "memory" : i == 1 ? "heat" : nullptr;
        if (key)
          out[key] = number(temp + "_input") / 1000;
      }
  }
  QFile f("/proc/meminfo");
  double total = 0, free = 0;
  if (f.open(QIODevice::ReadOnly))
    for (const auto &line : f.readAll().split('\n')) {
      const auto value = line.mid(line.indexOf(':') + 1).simplified().split(' ').value(0).toDouble() * 1024;
      if (line.startsWith("MemTotal:"))
        total = value;
      else if (line.startsWith("MemAvailable:"))
        free = value;
    }
  out["ram"] = total;
  out["ramUsed"] = total - free;
  // Le moteur est un enfant du serveur : lui seul porte le modèle.
  if (server.state() == QProcess::Running)
    for (const auto pid : children(server.processId())) {
      const auto [vram, ram] = footprint(pid);
      out["modelVram"] = out["modelVram"].toDouble() + vram;
      out["modelRam"] = out["modelRam"].toDouble() + ram;
    }
  return out;
}

QList<qint64> Bridge::children(qint64 pid) {
  QList<qint64> out;
  const QString tasks = "/proc/" + QString::number(pid) + "/task/";
  for (const auto &thread : QDir(tasks).entryList(QDir::Dirs | QDir::NoDotAndDotDot)) {
    QFile f(tasks + thread + "/children");
    if (f.open(QIODevice::ReadOnly))
      for (const auto &child : f.readAll().simplified().split(' '))
        if (!child.isEmpty())
          out << child.toLongLong();
  }
  return out;
}

std::pair<double, double> Bridge::footprint(qint64 pid) {
  const QString dir = "/proc/" + QString::number(pid) + "/";
  const auto field = [](const QByteArray &text, const QByteArray &name) {
    for (const auto &line : text.split('\n'))
      if (line.startsWith(name)) {
        const auto words = line.mid(name.size()).simplified().split(' ');
        const auto unit = words.value(1);
        return words.value(0).toDouble() * (unit == "MiB" ? 1048576 : unit.isEmpty() ? 1 : 1024);
      }
    return 0.0;
  };
  const auto read = [](const QString &path) {
    QFile f(path);
    return f.open(QIODevice::ReadOnly) ? f.readAll() : QByteArray();
  };
  // Un même client peut être ouvert par plusieurs descripteurs.
  QHash<QByteArray, double> clients;
  for (const auto &fd : QDir(dir + "fdinfo").entryList(QDir::Files)) {
    const auto text = read(dir + "fdinfo/" + fd);
    const auto at = text.indexOf("drm-client-id:");
    if (at >= 0)
      clients[text.mid(at, text.indexOf('\n', at) - at)] = field(text, "drm-memory-vram:");
  }
  double vram = 0;
  for (const auto bytes : clients)
    vram += bytes;
  return {vram, field(read(dir + "status"), "VmRSS:")};
}
