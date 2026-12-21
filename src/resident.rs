use crate::{
    advanced::Advanced,
    engine::{Llama, Request},
    memory::{self, Limits},
    model,
    monitor::Monitor,
    placement::{Cache, Candidate},
    trial_server::Trial,
    Result,
};
use serde_json::Value;
use std::{
    path::PathBuf,
    sync::{atomic::AtomicBool, Arc},
};

#[derive(clap::Args)]
pub struct Options {
    #[arg(long)]
    model: PathBuf,
    #[arg(long,default_value_t=2,value_parser=clap::value_parser!(u32).range(1..=1024))]
    threads: u32,
    #[arg(long,default_value_t=2048,value_parser=clap::value_parser!(u32).range(256..=32768))]
    context: u32,
    #[arg(long,default_value_t=128,value_parser=clap::value_parser!(u32).range(16..=2048))]
    batch: u32,
    #[arg(long,default_value="f16",value_parser=["f16","q8_0","q4_0"])]
    kv_type: String,
}

fn estimate(model: &Value, context: u32, batch: u32) -> u64 {
    let fields = &model["metadata"];
    let arch = fields["general.architecture"].as_str().unwrap_or("");
    let field = |name: &str| fields[format!("{arch}.{name}")].as_u64().filter(|n| *n > 0);
    let embedding = field("embedding_length").unwrap_or(4096);
    let layers = field("block_count").unwrap_or(32);
    let heads = field("attention.head_count");
    let kv_heads = field("attention.head_count_kv").or(heads);
    let width = heads.map_or(embedding, |n| embedding.div_ceil(n));
    let cell = kv_heads.map_or(embedding.saturating_mul(2), |n| {
        n.saturating_mul(
            field("attention.key_length")
                .unwrap_or(width)
                .saturating_add(field("attention.value_length").unwrap_or(width)),
        )
    });
    // Budget KV en F16 même si l’utilisateur demande un cache plus compact.
    let kv = cell
        .saturating_mul(2)
        .saturating_mul(layers)
        .saturating_mul(context as u64);
    let buffers = (256_u64 << 20).max(embedding.saturating_mul(batch as u64).saturating_mul(32));
    model["bytes"]
        .as_u64()
        .unwrap_or(0)
        .saturating_add(kv)
        .saturating_add(buffers)
}

pub fn run(engine: &Llama, opts: Options) -> Result<Value> {
    let cancelled = Arc::new(AtomicBool::new(false));
    for signal in [libc::SIGTERM, libc::SIGINT] {
        signal_hook::flag::register(signal, cancelled.clone())?;
    }
    let available = std::thread::available_parallelism()?.get();
    if opts.threads as usize > available {
        return Err(format!("ce processus dispose de {available} threads CPU au plus").into());
    }
    if opts.batch > opts.context {
        return Err("le batch ne peut pas dépasser le contexte".into());
    }
    let metadata = model::inspect(&opts.model, false)?;
    let path = model::entry(&metadata)?;
    let fields = &metadata["metadata"];
    let arch = fields["general.architecture"]
        .as_str()
        .ok_or("architecture GGUF inconnue")?;
    if fields[format!("{arch}.context_length")]
        .as_u64()
        .is_some_and(|n| n < u64::from(opts.context))
    {
        return Err("contexte demandé supérieur à celui du modèle résident".into());
    }
    let estimate = estimate(&metadata, opts.context, opts.batch);
    memory::require_ram(memory::SYSTEM_RESERVE, estimate)?;
    if cancelled.load(std::sync::atomic::Ordering::Relaxed) {
        return Ok(serde_json::json!({"stopped":true}));
    }
    let limits = Limits {
        reserve_ram_mib: 1024,
        max_as_mib: None,
        drm_card: None,
        reserve_vram_mib: None,
    };
    let c = Candidate {
        device: "cpu".into(),
        threads: opts.threads,
        layers: 0,
        cpu_experts: 0,
        cache: Cache::Host,
        flash: true,
        advanced: Advanced {
            strict: true,
            kv_type: Some(opts.kv_type),
            batch: Some(opts.batch),
            ubatch: Some(opts.batch.min(512)),
            no_op_offload: true,
            ..Default::default()
        },
    };
    let r = Request {
        path: &path,
        device: "cpu",
        prompt: "",
        context: opts.context,
        tokens: 0,
        timeout: 120,
        tuning: Some((&c, false)),
    };
    let mut trial = Trial::spawn_resident(engine, &r, limits)?;
    let mut monitor = Monitor::new(cancelled.clone(), limits);
    trial.stay_resident(&mut monitor, &cancelled, estimate)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grouped_kv_uses_its_own_head_count() {
        let grouped = serde_json::json!({"bytes":100000000,"metadata":{"general.architecture":"fixture",
            "fixture.block_count":16,"fixture.embedding_length":1024,"fixture.attention.head_count":16,
            "fixture.attention.head_count_kv":4}});
        let mut full = grouped.clone();
        full["metadata"]["fixture.attention.head_count_kv"] = 16.into();
        assert!(estimate(&full, 1024, 128) > estimate(&grouped, 1024, 128));
        assert!(estimate(&grouped, 2048, 128) > estimate(&grouped, 1024, 128));
    }
}
