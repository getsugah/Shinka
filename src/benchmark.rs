use crate::{
    engine::{Llama, Request},
    hardware, model,
    monitor::Monitor,
    storage::Store,
    Result,
};
use serde_json::{json, Value};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Instant,
};

#[derive(clap::Args)]
pub struct Options {
    /// Identifiant interrompu, avec les mêmes paramètres
    #[arg(long)]
    resume: Option<i64>,
    #[command(flatten)]
    limits: crate::memory::Limits,
    #[arg(long)]
    model: PathBuf,
    #[arg(long, default_value = "cpu")]
    device: String,
    #[arg(long,default_value_t=512,value_parser=clap::value_parser!(u32).range(128..=131072))]
    context: u32,
    #[arg(long,default_value_t=32,value_parser=clap::value_parser!(u32).range(2..=4096))]
    tokens: u32,
    #[arg(long,default_value_t=3,value_parser=clap::value_parser!(u32).range(1..=20))]
    repeats: u32,
    #[arg(long,default_value_t=120,value_parser=clap::value_parser!(u64).range(1..=3600))]
    timeout: u64,
}

pub fn measurement(lines: &[String], key: &str) -> Option<(f64, Option<u32>)> {
    lines.iter().find_map(|line| {
        let (label, value) = line.split_once("common_perf_print:")?.1.split_once('=')?;
        if label.trim() != key {
            return None;
        }
        let mut fields = value.split_whitespace();
        let ms = fields.next()?.parse::<f64>().ok()?;
        if !ms.is_finite() || ms <= 0.0 || fields.next()? != "ms" {
            return None;
        }
        let count = if fields.next() == Some("/") {
            fields.next()?.parse::<u32>().ok().filter(|n| *n > 0)
        } else {
            None
        };
        Some((ms, count))
    })
}
pub fn rates(lines: &[String]) -> Result<[f64; 2]> {
    let rate = |key| {
        measurement(lines, key)
            .and_then(|(ms, n)| Some(1000. * n? as f64 / ms))
            .filter(|n| n.is_finite())
            .ok_or_else(|| format!("mesure absente ou invalide : {key}"))
    };
    Ok([rate("prompt eval time")?, rate("eval time")?])
}
pub fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    let n = values.len();
    (values[(n - 1) / 2] + values[n / 2]) / 2.
}
pub fn run(llama: &Llama, opts: Options) -> Result<Value> {
    let Options {
        resume,
        limits,
        model,
        device,
        context,
        tokens,
        repeats,
        timeout,
    } = opts;
    if tokens > context - 64 {
        return Err("réserver au moins 64 tokens pour le prompt".into());
    }
    let path = model.canonicalize()?;
    let metadata = model::inspect(&path, true)?;
    let path = model::entry(&metadata)?;
    let mut db = Store::open()?;
    let _lock = db.lock_benchmark()?;
    let prompt = "Once upon a time, a little girl found a book in the garden. She opened it and";
    let probe = llama.probe()?;
    let hardware = hardware::report();
    let gpus: Vec<_> = hardware["gpus"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|g| json!([g["vendor"], g["device"], g["driver"], g["vram_bytes"]]))
        .collect();
    let devices: Vec<_> = probe["detected_devices"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|d| {
            let name = d["description"]
                .as_str()
                .unwrap_or("")
                .split(" MiB,")
                .next();
            json!([d["id"], name])
        })
        .collect();
    let identity = json!({
        "sha256":metadata["sha256"],"engine":probe["version"],"devices":devices,
        "cpu":hardware["cpu"],"gpus":gpus,"kernel":hardware["kernel"],
        "device":device,"context":context,"tokens":tokens,"repeats":repeats,
        "seed":42,"prompt":prompt,"shinka":env!("CARGO_PKG_VERSION"),
        "max_as_mib":limits.max_as_mib,"drm_card":limits.drm_card,
        "reserve_ram_mib":limits.reserve_ram_mib,"reserve_vram_mib":limits.reserve_vram_mib
    });
    let cancelled = Arc::new(AtomicBool::new(false));
    for signal in [libc::SIGINT, libc::SIGTERM] {
        signal_hook::flag::register(signal, cancelled.clone())?;
    }
    let config = json!({
        "identity":identity,"resumed_from":resume,"model":metadata,"engine":probe,
        "hardware":hardware,"device":device,"context":context,"tokens":tokens,
        "repeats":repeats,"timeout_s":timeout,"seed":42,"prompt":prompt,"shinka":env!("CARGO_PKG_VERSION")
    });
    let (id, previous) = db.start(config, resume)?;
    let reused = previous.len() as u32;
    let (mut pp, mut tg): (Vec<_>, Vec<_>) = previous.into_iter().map(|[p, g]| (p, g)).unzip();
    // Always perform a fresh warmup, even on resume.
    for n in std::iter::once(0).chain(reused + 1..=repeats) {
        let mut monitor = Monitor::new(cancelled.clone(), limits);
        let start = Instant::now();
        let outcome = llama
            .generate(
                Request {
                    path: &path,
                    device: &device,
                    prompt,
                    context,
                    tokens,
                    timeout,
                    tuning: None,
                },
                &probe,
                Some(&mut monitor),
            )
            .and_then(|_| rates(&monitor.timings));
        let mut trial = json!({"ordinal":n,"warmup":n==0,"wall_ms":start.elapsed().as_millis(),"first_output_ms":monitor.first_output_ms,"load_ms":measurement(&monitor.timings,"load time").map(|v|v.0),"activity":monitor.activity(),"raw":monitor.timings,"samples":monitor.samples});
        match outcome {
            Ok([p, g]) => {
                trial["prompt_tps"] = json!(p);
                trial["decode_tps"] = json!(g);
                db.record(id, n, trial)?;
                if n > 0 {
                    pp.push(p);
                    tg.push(g);
                }
            }
            Err(e) => {
                trial["error"] = json!(e.to_string());
                db.record(id, n, trial)?;
                let state = if cancelled.load(Ordering::Relaxed) {
                    "cancelled"
                } else {
                    "failed"
                };
                db.finish(id, state, &json!({"error":e.to_string()}))?;
                return Err(format!("essai {id} : {e}").into());
            }
        }
    }
    let report = json!({"id":id,"reused":reused,"device":device,"repeats":repeats,"median_prompt_tps":median(pp),"median_decode_tps":median(tg)});
    db.finish(id, "completed", &report)?;
    Ok(report)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn separates_prompt_and_decode() {
        let mut lines = vec![
            "I common_perf_print: prompt eval time = 20 ms / 10 tokens".into(),
            "I common_perf_print: eval time = 100 ms / 5 runs".into(),
        ];
        assert_eq!(rates(&lines).unwrap(), [500., 50.]);
        lines.pop();
        assert!(rates(&lines).is_err());
        lines.push("I common_perf_print: eval time = NaN ms / 5 runs".into());
        assert!(rates(&lines).is_err());
    }
    #[test]
    fn even_and_odd_medians() {
        assert_eq!(median(vec![9., 1., 3.]), 3.);
        assert_eq!(median(vec![9., 1.]), 5.);
    }
}
