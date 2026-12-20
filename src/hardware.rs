use serde_json::{json, Value};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};
fn read(p: impl AsRef<Path>) -> Option<String> {
    Some(fs::read_to_string(p).ok()?.trim().into())
}
pub fn number(p: impl AsRef<Path>) -> Option<u64> {
    read(p)?.parse().ok()
}
pub fn entries(p: &str, prefix: &str) -> Vec<PathBuf> {
    let mut paths: Vec<_> = fs::read_dir(p)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            e.file_name()
                .to_string_lossy()
                .strip_prefix(prefix)
                .is_some_and(|n| n.parse::<u32>().is_ok())
        })
        .map(|e| e.path())
        .collect();
    paths.sort();
    paths
}
fn field<'a>(s: &'a str, key: &str) -> Option<&'a str> {
    s.lines()
        .filter_map(|l| l.split_once(':'))
        .find(|(k, _)| k.trim() == key)
        .map(|(_, v)| v.trim())
}
pub fn report() -> Value {
    let info = read("/proc/cpuinfo").unwrap_or_default();
    let cores: BTreeSet<_> = entries("/sys/devices/system/cpu", "cpu")
        .iter()
        .filter_map(|p| read(p.join("topology/thread_siblings_list")))
        .collect();
    let mem = read("/proc/meminfo").unwrap_or_default();
    let kib = |key| {
        field(&mem, key)?
            .split_whitespace()
            .next()?
            .parse::<u64>()
            .ok()
    };
    let caches:Vec<_>=entries("/sys/devices/system/cpu/cpu0/cache","index").iter().map(|p|json!({"level":number(p.join("level")),"type":read(p.join("type")),"size":read(p.join("size")),"shared":read(p.join("shared_cpu_list"))})).collect();
    let nodes: Vec<_> = entries("/sys/devices/system/node", "node")
        .iter()
        .map(|p| json!({"node":p.file_name().and_then(|n|n.to_str()),"cpus":read(p.join("cpulist"))}))
        .collect();
    let gpus:Vec<_>=entries("/sys/class/drm","card").iter().map(|card|{
let p=card.join("device");
let total=number(p.join("mem_info_vram_total"));
let used=number(p.join("mem_info_vram_used"));
json!({"card":card,"vendor":read(p.join("vendor")),"device":read(p.join("device")),"driver":fs::read_link(p.join("driver")).ok().and_then(|d|d.file_name().map(|n|n.to_string_lossy().to_string())),"vram_bytes":total,"free_bytes_estimate":total.zip(used).and_then(|(a,b)|a.checked_sub(b)),"pcie_speed":read(p.join("current_link_speed")),"pcie_width":number(p.join("current_link_width"))})
}).collect();
    let sensors = sensors();
    json!({"kernel":read("/proc/sys/kernel/osrelease"),"cpu":{"arch":std::env::consts::ARCH,"model":field(&info,"model name"),"flags":field(&info,"flags"),"physical_cores":(!cores.is_empty()).then_some(cores.len()),"logical":info.lines().filter(|l|l.starts_with("processor")).count(),"cpu0_caches":caches,"numa":nodes},"ram_kib":kib("MemTotal"),"available_kib":kib("MemAvailable"),"gpus":gpus,"hwmon":sensors,"memory_pressure":read("/proc/pressure/memory"),"loadavg":read("/proc/loadavg")})
}

pub fn sensors() -> Vec<Value> {
    let sensors:Vec<_>=entries("/sys/class/hwmon","hwmon").iter().map(|p|json!({"name":read(p.join("name")),"temp1_millicelsius":number(p.join("temp1_input")),"power1_microwatts":number(p.join("power1_average"))})).collect();
    sensors
}
