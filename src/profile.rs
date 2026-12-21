use crate::{
    engine::{Llama, Request},
    model,
    placement::{Cache, Candidate},
    storage::Store,
    Result,
};
use serde_json::{json, Value};
use std::path::PathBuf;

pub struct Loaded {
    pub id: i64,
    pub path: PathBuf,
    pub context: u32,
    pub candidate: Candidate,
    pub probe: Value,
    pub model: Value,
}
impl Loaded {
    pub fn load(engine: &Llama, id: Option<i64>) -> Result<Self> {
        let db = Store::open()?;
        let id = id
            .or(db.active()?)
            .ok_or("aucun profil actif, lancer optimize puis profiles activate ID")?;
        let profile = db.profiles(Some(id))?;
        let config = &profile["config"];
        let recorded = &config["model"];
        let path = model::entry(recorded)?;
        let current = model::inspect(&path, true)?;
        if current["sha256"] != recorded["sha256"] {
            return Err("modèle modifié, nouvelle optimisation nécessaire".into());
        }
        let probe = engine.probe()?;
        if probe["version"] != config["engine"]["version"] {
            return Err("version du moteur modifiée, revalidation nécessaire".into());
        }
        let params = &profile["report"]["winner"]["parameters"];
        let device = params["device"]
            .as_str()
            .ok_or("périphérique manquant")?
            .to_owned();
        if device != "cpu" {
            let find = |value: &Value| {
                value["detected_devices"]
                    .as_array()?
                    .iter()
                    .find(|d| d["id"] == device)?["description"]
                    .as_str()?
                    .split(" MiB,")
                    .next()
                    .map(str::to_owned)
            };
            if find(&probe).is_none() || find(&probe) != find(&config["engine"]) {
                return Err("GPU absent ou différent du profil".into());
            }
        }
        let candidate = Candidate {
            device,
            threads: serde_json::from_value(params["threads"].clone())?,
            layers: serde_json::from_value(params["gpu_layers"].clone())?,
            cpu_experts: params["cpu_expert_prefix"]
                .as_u64()
                .unwrap_or(0)
                .try_into()?,
            cache: match params["kv"].as_str() {
                Some("f16_cpu") => Cache::Host,
                Some("f16") | None => Cache::Auto,
                _ => return Err("cache non validé".into()),
            },
            flash: params["flash_attention"].as_bool().unwrap_or(true),
            advanced: if params["advanced"].is_null() {
                Default::default()
            } else {
                serde_json::from_value(params["advanced"].clone())?
            },
        };
        Ok(Self {
            id,
            path,
            context: serde_json::from_value(config["context"].clone())?,
            candidate,
            probe,
            model: current,
        })
    }
    pub fn activate(&self) -> Result<Value> {
        Store::open()?.activate(self.id)?;
        Ok(json!({"active":self.id,"parameters":self.candidate.json(),"context":self.context}))
    }
    pub fn generate(&self, engine: &Llama, prompt: &str, tokens: u32) -> Result<Value> {
        if tokens < 2 || tokens >= self.context || prompt.trim().is_empty() {
            return Err("texte ou longueur invalide".into());
        }
        let request = Request {
            path: &self.path,
            device: &self.candidate.device,
            prompt,
            context: self.context,
            tokens,
            timeout: 600,
            tuning: Some((&self.candidate, false)),
        };
        let generation = if self.candidate.advanced.strict {
            let limits = crate::memory::Limits {
                reserve_ram_mib: 1024,
                max_as_mib: None,
                drm_card: None,
                reserve_vram_mib: None,
            };
            let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            for signal in [libc::SIGINT, libc::SIGTERM] {
                signal_hook::flag::register(signal, stop.clone())?;
            }
            let mut monitor = crate::monitor::Monitor::new(stop, limits);
            let mut result = crate::trial_server::Trial::spawn(engine, &request, limits)?
                .measure(&request, &mut monitor)?;
            result["device"] = json!(self.candidate.device);
            result["requested_tokens"] = json!(tokens);
            result["version"] = self.probe["version"].clone();
            result
        } else {
            engine.generate(request, &self.probe, None)?
        };
        Ok(json!({"profile":self.id,"generation":generation}))
    }
}
