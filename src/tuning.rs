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
        if self.draft.as_deref() == Some("mtp") && model["mtp"] != true {
            return Err("ce modèle ne contient pas de couche MTP".into());
        }
        if self.kv() != "f16" && !c.flash {
            return Err("cache KV quantifié : Flash Attention est nécessaire".into());
        }
        if self.expert_cache.is_some_and(|n| n > 0) && (c.layers == 0 || c.cpu_experts == 0) {
            return Err("cache d’experts : aucun expert en mémoire avec ce réglage".into());
        }
        Ok(())
    }
    fn kv(&self) -> &str {
        self.kv_type.as_deref().unwrap_or("f16")
    }
    /// Arguments not already covered by the candidate.
    pub fn args(&self) -> Vec<String> {
        let mut out: Vec<String> = ["--cache-type-k", self.kv(), "--cache-type-v", self.kv()]
            .map(String::from)
            .into();
        let mut add = |flag: &str, value: String| out.extend([flag.into(), value]);
        // The engine uses 2048 and 512. A micro-batch larger than the batch would be cut.
        let batch = self.ubatch.filter(|n| *n > self.batch.unwrap_or(2048));
        if let Some(n) = batch.or(self.batch) {
            add("--batch-size", n.to_string());
        }
        if let Some(n) = self.ubatch {
            add("--ubatch-size", n.to_string());
        }
        if let Some(n) = self.prompt_cache {
            add("--cache-ram", n.to_string());
        }
        match self.draft.as_deref() {
            Some("mtp") => {
                add("--spec-type", "draft-mtp".into());
                if let Some(n) = self.draft_tokens {
                    add("--spec-draft-n-max", n.to_string());
                }
            }
            Some("ngram") => add("--spec-type", "ngram-simple".into()),
            _ => {}
        }
        if let Some(n) = self.expert_cache.filter(|n| *n > 0) {
            add("--moe-cache-mib", n.to_string());
        }
        out
    }
    pub fn json(&self) -> Value {
        json!({"batch":self.batch,"ubatch":self.ubatch,"kv_type":self.kv(),
            "prompt_cache_mib":self.prompt_cache,"draft":self.draft.as_deref().unwrap_or("none"),
            "draft_tokens":self.draft_tokens,"expert_cache_mib":self.expert_cache})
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
        }
    }
    #[test]
    fn defaults_change_nothing() {
        let (mut c, t) = (candidate(), Tuning::default());
        t.apply(&mut c, &json!({})).unwrap();
        assert_eq!(c, candidate());
        assert_eq!(t.args().join(" "), "--cache-type-k f16 --cache-type-v f16");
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
        assert_eq!(t.args().join(" "), "--cache-type-k q8_0 --cache-type-v q8_0 --batch-size 4096 --ubatch-size 4096 --spec-type draft-mtp --spec-draft-n-max 2 --moe-cache-mib 1024");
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
