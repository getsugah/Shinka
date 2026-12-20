use serde_json::{json, Value};
use std::{
    fs,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};

pub struct Monitor {
    pub limits: crate::memory::Limits,
    cancelled: Arc<AtomicBool>,
    next: Duration,
    baseline: Counters,
    faults: Option<u64>,
    pub samples: Vec<Value>,
    pub first_output_ms: Option<u128>,
    pub timings: Vec<String>,
}

impl Monitor {
    pub fn new(cancelled: Arc<AtomicBool>, limits: crate::memory::Limits) -> Self {
        Self {
            limits,
            cancelled,
            next: Duration::ZERO,
            baseline: Counters::read(),
            faults: None,
            samples: vec![],
            first_output_ms: None,
            timings: vec![],
        }
    }
    pub fn activity(&self) -> Value {
        let mut result = Counters::read().delta(self.baseline);
        result["process_major_faults"] = json!(self.faults);
        result
    }
    pub fn poll(&mut self, pid: u32, time: Duration, output: u64) -> bool {
        if let Some(n) = fs::read_to_string(format!("/proc/{pid}/stat"))
            .ok()
            .and_then(|s| major_faults(&s))
        {
            self.faults = Some(n)
        }
        if output > 0 {
            self.first_output_ms.get_or_insert(time.as_millis());
        }
        if time >= self.next {
            let status = fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
            let peak = status.lines().find_map(|s| {
                s.strip_prefix("VmHWM:")?
                    .split_whitespace()
                    .next()?
                    .parse::<u64>()
                    .ok()
            });
            let mut free = serde_json::Map::new();
            let mut cards = serde_json::Map::new();
            for card in crate::hardware::entries("/sys/class/drm", "card") {
                let path = card.join("device/mem_info_vram_used");
                if let Some(bytes) = crate::hardware::number(path) {
                    if let Some(total) =
                        crate::hardware::number(card.join("device/mem_info_vram_total"))
                    {
                        free.insert(card.display().to_string(), json!(total.checked_sub(bytes)));
                    }
                    cards.insert(card.display().to_string(), json!(bytes));
                }
            }
            self.samples.push(json!({"ms":time.as_millis(),"rss_high_water_kib":peak,"system_vram_used_bytes":cards,
            "activity":self.activity(),"free_vram_estimate_bytes":free,"pressure":fs::read_to_string("/proc/pressure/memory").ok(),"sensors":crate::hardware::sensors()}));
            self.next =
                time + Duration::from_millis(if self.samples.len() < 100 { 100 } else { 1000 });
        }
        self.cancelled.load(Ordering::Relaxed)
    }
}

#[derive(Default, Copy, Clone)]
struct Counters {
    swap_in: Option<u64>,
    swap_out: Option<u64>,
    major: Option<u64>,
    some: Option<u64>,
    full: Option<u64>,
}
fn pressure_total(text: &str, kind: &str) -> Option<u64> {
    text.lines()
        .find(|line| line.starts_with(kind))?
        .split_whitespace()
        .find_map(|s| s.strip_prefix("total=")?.parse().ok())
}
impl Counters {
    fn read() -> Self {
        let text = fs::read_to_string("/proc/vmstat").unwrap_or_default();
        let value = |key: &str| {
            text.lines()
                .find_map(|s| s.strip_prefix(key)?.parse::<u64>().ok())
        };
        let psi = fs::read_to_string("/proc/pressure/memory").unwrap_or_default();
        Self {
            swap_in: value("pswpin "),
            swap_out: value("pswpout "),
            major: value("pgmajfault "),
            some: pressure_total(&psi, "some "),
            full: pressure_total(&psi, "full "),
        }
    }
    fn delta(self, start: Self) -> Value {
        let diff = |a: Option<u64>, b: Option<u64>| a?.checked_sub(b?);
        json!({"swap_in_pages":diff(self.swap_in,start.swap_in),"swap_out_pages":diff(self.swap_out,start.swap_out),
        "system_major_faults":diff(self.major,start.major),"psi_some_us":diff(self.some,start.some),"psi_full_us":diff(self.full,start.full)})
    }
}
fn major_faults(stat: &str) -> Option<u64> {
    // Field 12, after the parenthesized comm (which can contain spaces and ')').
    stat.rsplit_once(") ")?
        .1
        .split_whitespace()
        .nth(9)?
        .parse()
        .ok()
}

/// Only compare identical repeated measurements, never an idle system with
/// a different placement or a different context. This is not causal attribution.
pub fn swap_comparisons(trials: &[Value]) -> Vec<Value> {
    let mut groups = Vec::<(Value, Value, [Vec<f64>; 2])>::new();
    for row in trials {
        if row["stage"] != "measurement" {
            continue;
        }
        let a = &row["activity"];
        let (Some(input), Some(output), Some(speed)) = (
            a["swap_in_pages"].as_u64(),
            a["swap_out_pages"].as_u64(),
            row["decode_tps"].as_f64(),
        ) else {
            continue;
        };
        let index = groups
            .iter()
            .position(|(c, p, _)| c == &row["candidate"] && p == &row["prompt_tokens"])
            .unwrap_or_else(|| {
                groups.push((
                    row["candidate"].clone(),
                    row["prompt_tokens"].clone(),
                    Default::default(),
                ));
                groups.len() - 1
            });
        groups[index].2[usize::from(input > 0 || output > 0)].push(speed);
    }
    groups.into_iter().filter_map(|(candidate,prompt,[idle,active])|{
        if idle.is_empty() || active.is_empty(){return None}
        let idle_n=idle.len();
        let active_n=active.len();
        let a=crate::benchmark::median(idle);
        let b=crate::benchmark::median(active);
        Some(json!({"candidate":candidate,"prompt_tokens":prompt,"idle_n":idle_n,"active_n":active_n,
        "idle_decode_tps":a,"active_decode_tps":b,"observed_delta_percent":100.*(b/a-1.)}))
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn swap_comparison_requires_matched_contexts() {
        let sample = |n, s, t| json!({"stage":"measurement","candidate":"a","prompt_tokens":n,"activity":{"swap_in_pages":s,"swap_out_pages":0},"decode_tps":t});
        let mut rows = vec![sample(512, 0, 10), sample(2048, 1, 6)];
        assert!(swap_comparisons(&rows).is_empty());
        rows.push(sample(512, 2, 5));
        assert_eq!(swap_comparisons(&rows)[0]["observed_delta_percent"], -50.);
    }
    #[test]
    fn accounting() {
        assert_eq!(
            major_faults("10 (complex ) name) S 4 5 6 7 8 9 10 11 123 13"),
            Some(123)
        );
        let start = Counters {
            swap_in: Some(40),
            swap_out: Some(11),
            ..Default::default()
        };
        let end = Counters {
            swap_in: Some(40),
            swap_out: Some(14),
            ..Default::default()
        };
        let d = end.delta(start);
        assert_eq!(d["swap_in_pages"], 0);
        assert_eq!(d["swap_out_pages"], 3);
        assert!(d["psi_some_us"].is_null());
        assert!(start.delta(end)["swap_out_pages"].is_null());
    }
}
