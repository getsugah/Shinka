// Engine settings chosen by hand, applied on top of a measured profile.
use crate::{
    placement::{Cache, Candidate},
    Result,
};
use serde_json::{json, Value};

#[derive(clap::Args, Debug, Clone, Default)]
pub struct Tuning {
    /// Tokens traités par lot
    #[arg(long,value_parser=clap::value_parser!(u32).range(32..=16384))]
    batch: Option<u32>,
    /// Tokens calculés à la fois ; le lot est agrandi si besoin
    #[arg(long,value_parser=clap::value_parser!(u32).range(16..=8192))]
    ubatch: Option<u32>,
    /// Format du cache KV
    #[arg(long,value_parser=["f16","q8_0","q4_0"])]
    kv_type: Option<String>,
    /// Emplacement du cache KV
    #[arg(long,value_parser=["card","memory"])]
    kv_place: Option<String>,
    #[arg(long,value_parser=["auto","off"])]
    flash: Option<String>,
    /// Mémoire gardée pour les discussions déjà lues, en Mio
    #[arg(long,value_parser=clap::value_parser!(u32).range(0..=131072))]
    prompt_cache: Option<u32>,
    /// Tokens proposés d’avance : par le modèle (mtp) ou d’après le texte (ngram)
    #[arg(long,value_parser=["none","mtp","ngram"])]
    draft: Option<String>,
    /// Tokens proposés à la fois avec mtp
    #[arg(long,value_parser=clap::value_parser!(u32).range(1..=16))]
    draft_tokens: Option<u32>,
    /// Place sur la carte pour les experts gardés en mémoire, en Mio
    #[arg(long,value_parser=clap::value_parser!(u32).range(0..=131072))]
    expert_cache: Option<u32>,
    #[arg(long,value_parser=clap::value_parser!(u32).range(0..=4096))]
    gpu_layers: Option<u32>,
    #[arg(long,value_parser=clap::value_parser!(u32).range(0..=4096))]
    cpu_experts: Option<u32>,
    #[arg(long,value_parser=clap::value_parser!(u32).range(1..=1024))]
    threads: Option<u32>,
    #[arg(long,value_parser=clap::value_parser!(u32).range(1..=1024))]
    batch_threads: Option<u32>,
    #[arg(long,value_parser=["auto","none","mmap","mlock","mmap+mlock"])]
    load_mode: Option<String>,
    #[arg(long,value_parser=["auto","off"])]
    op_offload: Option<String>,
    #[arg(long,value_parser=["auto","profile"])]
    affinity: Option<String>,
}
impl Tuning {
    pub fn apply(&self, c: &mut Candidate, model: &Value) -> Result<()> {
        if c.device == "cpu" && self.gpu_layers.is_some_and(|n| n > 0) {
            return Err("ce réglage n’utilise pas la carte, relancer optimize".into());
        }
        c.layers = self.gpu_layers.unwrap_or(c.layers);
        c.cpu_experts = self.cpu_experts.unwrap_or(c.cpu_experts);
        c.threads = self.threads.unwrap_or(c.threads);
        if let Some(place) = &self.kv_place {
            c.cache = if place == "memory" {
                Cache::Host
            } else {
                Cache::Auto
            };
        }
        if let Some(flash) = &self.flash {
            c.flash = flash != "off";
        }
        let a = &mut c.advanced;
        if self.draft.is_some() {
            a.draft = self.draft.clone();
            a.draft_tokens = None;
        }
        a.draft_tokens = self.draft_tokens.or(a.draft_tokens);
        a.expert_cache = self.expert_cache.or(a.expert_cache);
        a.kv_type = self.kv_type.clone().or(a.kv_type.take());
        a.ubatch = self.ubatch.or(a.ubatch);
        a.batch = self.batch.or(a.batch);
        a.batch_threads = self.batch_threads.or(a.batch_threads);
        a.load_mode = self.load_mode.clone().or(a.load_mode.take());
        if let Some(value) = &self.op_offload {
            a.no_op_offload = value == "off";
        }
        if self.affinity.as_deref() == Some("auto")
            || (self.threads.is_some() && self.affinity.is_none())
        {
            a.cpu_mask = None;
        }
        if self.flash.as_deref() == Some("off") && self.kv_type.is_none() {
            a.kv_type = None;
        }
        if let Some(n) = a.ubatch.filter(|n| *n > a.batch.unwrap_or(2048)) {
            a.batch = Some(n);
        }
        if a.draft.as_deref() == Some("mtp") && model["mtp"] != true {
            return Err("ce modèle ne contient pas de couche MTP".into());
        }
        if a.kv_type.as_deref().is_some_and(|kv| kv != "f16") && !c.flash {
            return Err("cache KV quantifié : Flash Attention est nécessaire".into());
        }
        if a.expert_cache.is_some_and(|n| n > 0) && (c.layers == 0 || c.cpu_experts == 0) {
            return Err("cache d’experts : aucun expert en mémoire avec ce réglage".into());
        }
        Ok(())
    }
    pub fn active_args(&self, c: &Candidate) -> Vec<String> {
        let mut a = c.advanced.clone();
        a.kv_type.get_or_insert_with(|| "f16".into());
        // Keep the old profiles usable on engines without speculative flags.
        if !a.strict && a.draft.as_deref() == Some("none") {
            a.draft = None;
        }
        let mut args = a.args();
        if let Some(n) = self.prompt_cache {
            args.extend(["--cache-ram".into(), n.to_string()]);
        }
        args
    }
    pub fn json(&self, c: &Candidate) -> Value {
        let a = &c.advanced;
        json!({"batch":a.batch,"ubatch":a.ubatch,"kv_type":a.kv_type.as_deref().unwrap_or("f16"),
            "prompt_cache_mib":self.prompt_cache,"draft":a.draft.as_deref().unwrap_or("none"),
            "draft_tokens":a.draft_tokens,"expert_cache_mib":a.expert_cache,
            "batch_threads":a.batch_threads,"load_mode":a.load_mode,"no_op_offload":a.no_op_offload,"cpu_mask":a.cpu_mask})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn candidate() -> Candidate {
        Candidate {
            device: "Vulkan0".into(),
            threads: 8,
            layers: 42,
            cpu_experts: 14,
            cache: Cache::Auto,
            flash: true,
            advanced: Default::default(),
        }
    }
    #[test]
    fn defaults_change_nothing() {
        let (mut c, t) = (candidate(), Tuning::default());
        t.apply(&mut c, &json!({})).unwrap();
        assert_eq!(c, candidate());
        assert_eq!(
            t.active_args(&c).join(" "),
            "--cache-type-k f16 --cache-type-v f16"
        );
    }
    #[test]
    fn measured_settings_round_trip_and_can_be_overridden() {
        let mut c = candidate();
        c.advanced = crate::advanced::Advanced {
            strict: true,
            draft: Some("mtp".into()),
            draft_tokens: Some(2),
            expert_cache: Some(512),
            kv_type: Some("q8_0".into()),
            ..Default::default()
        };
        let original = c.advanced.clone();
        assert_eq!(
            serde_json::from_value::<crate::advanced::Advanced>(c.json()["advanced"].clone())
                .unwrap(),
            original
        );
        let defaults = Tuning::default();
        defaults.apply(&mut c, &json!({"mtp":true})).unwrap();
        assert_eq!(c.advanced, original);
        let overrides = Tuning {
            flash: Some("off".into()),
            draft: Some("none".into()),
            expert_cache: Some(0),
            ..Default::default()
        };
        overrides.apply(&mut c, &json!({"mtp":true})).unwrap();
        let args = overrides.active_args(&c).join(" ");
        assert!(args.contains("--spec-type none") && args.contains("--cache-type-k f16"));
        assert!(!args.contains("--spec-draft-n-max") && !args.contains("--moe-cache-mib"));
    }
    #[test]
    fn writes_engine_arguments() {
        let t = Tuning {
            ubatch: Some(4096),
            kv_type: Some("q8_0".into()),
            draft: Some("mtp".into()),
            draft_tokens: Some(2),
            expert_cache: Some(1024),
            cpu_experts: Some(20),
            ..Default::default()
        };
        let mut c = candidate();
        assert!(t.apply(&mut c, &json!({"mtp":false})).is_err());
        t.apply(&mut c, &json!({"mtp":true})).unwrap();
        assert_eq!((c.layers, c.cpu_experts), (42, 20));
        let args = t.active_args(&c).join(" ");
        for pair in [
            "--cache-type-k q8_0",
            "--cache-type-v q8_0",
            "--batch-size 4096",
            "--ubatch-size 4096",
            "--spec-type draft-mtp",
            "--spec-draft-n-max 2",
            "--moe-cache-mib 1024",
        ] {
            assert!(args.contains(pair), "{args}");
        }
    }
    #[test]
    fn refuses_impossible_settings() {
        let mut c = candidate();
        c.cpu_experts = 0;
        let cache = Tuning {
            expert_cache: Some(1024),
            ..Default::default()
        };
        assert!(cache.apply(&mut c, &json!({})).is_err());
        let kv = Tuning {
            kv_type: Some("q4_0".into()),
            flash: Some("off".into()),
            ..Default::default()
        };
        assert!(kv.apply(&mut candidate(), &json!({})).is_err());
        let layers = Tuning {
            gpu_layers: Some(4),
            ..Default::default()
        };
        c.device = "cpu".into();
        assert!(layers.apply(&mut c, &json!({})).is_err());
    }
}
