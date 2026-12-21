use crate::{
    benchmark::{measurement, median, rates},
    engine::{Llama, Request},
    hardware,
    memory::Limits,
    model,
    monitor::Monitor,
    placement::{available_bytes, free_bytes, Cache, Candidate, Layout},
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
    time::{Duration, Instant},
};

#[derive(Clone, Copy, PartialEq, clap::ValueEnum)]
enum Depth {
    Quick,
    Deep,
}
#[derive(clap::Args)]
pub struct Options {
    /// Émettre les étapes de mesure en JSON sur stderr.
    #[arg(long)]
    progress: bool,
    #[arg(long)]
    model: PathBuf,
    #[arg(long,default_value_t=16384,value_parser=clap::value_parser!(u32).range(256..=131072))]
    context: u32,
    #[arg(long, default_value = "quick")]
    depth: Depth,
    #[arg(long,default_value="balanced",value_parser=["balanced"])]
    objective: String,
    /// Identifiant exact donné par engine, cpu, ou auto
    #[arg(long, default_value = "auto")]
    device: String,
    #[arg(long,value_parser=clap::value_parser!(u64).range(1..=86400))]
    budget_seconds: Option<u64>,
    #[command(flatten)]
    limits: Limits,
}
// The first tokens of an answer are slower: a short answer understates the speed.
const TOKENS: u32 = 256;
/// Longest answer that still fits after the longest prompt.
fn room(context: u32) -> u32 {
    TOKENS.min(context - levels(context, false).last().unwrap() - 4)
}
const TEXT:&str=" Once upon a time, the little girl went home. She found a blue book in the garden and read it to her friends.";
// The whole context is allocated by every trial. Filling more than 15000 tokens would take
// minutes per trial without changing the ranking.
fn levels(context: u32, deep: bool) -> Vec<u32> {
    let filled = context.min(16384);
    let last = (filled * 11 / 12).min(filled - 40);
    let first = (context / 4).min(512);
    let mut sizes = vec![first];
    if deep {
        if last > 8192 {
            sizes.push(4096)
        }
        if sizes.len() == 1 {
            sizes.push(context / 2)
        }
    }
    sizes.push(last);
    sizes
}
struct Search<'a> {
    engine: &'a Llama,
    opts: &'a Options,
    probe: Value,
    stop: Arc<AtomicBool>,
    end: Instant,
    layout: Layout,
    qwen: bool,
    baseline: Option<Value>,
    features: Value,
    mtp: bool,
}
impl Search<'_> {
    fn remaining(&self) -> Result<u64> {
        if self.stop.load(Ordering::Relaxed) {
            return Err("annulation".into());
        }
        let seconds = self.end.saturating_duration_since(Instant::now()).as_secs();
        if seconds == 0 {
            return Err("budget épuisé".into());
        }
        Ok(seconds.min(1800))
    }
    fn monitor(&self) -> Monitor {
        Monitor::new(self.stop.clone(), self.opts.limits)
    }
    fn prompts(&self, deep: bool) -> Result<Vec<(String, u32)>> {
        let mut result = vec![];
        let mut ratio = 3.0;
        for target in levels(self.opts.context, deep) {
            let mut accepted = None;
            for _ in 0..5 {
                let len = ((target as f64 * ratio) as usize).clamp(1, 120000);
                let mut text = TEXT.repeat(len.div_ceil(TEXT.len()))[..len].to_string();
                if self.qwen {
                    text=format!("<|im_start|>user\nContinue this story: {text}<|im_end|>\n<|im_start|>assistant\n<think>");
                }
                let actual = self.engine.count_tokens(
                    &self.opts.model,
                    &text,
                    self.remaining()?,
                    &mut self.monitor(),
                )?;
                if actual == 0 {
                    return Err("tokenisation vide".into());
                }
                ratio = len as f64 / actual as f64;
                if actual.abs_diff(target) <= 3
                    && actual + room(self.opts.context) < self.opts.context
                {
                    accepted = Some((text, actual));
                    break;
                }
            }
            result.push(accepted.ok_or("calibrage du prompt impossible")?);
        }
        Ok(result)
    }
}
fn candidates(opts: &Options, probe: &Value, hw: &Value, layout: &Layout) -> Vec<Candidate> {
    let available = std::thread::available_parallelism().map_or(1, |n| n.get() as u32);
    let cores = (hw["cpu"]["physical_cores"]
        .as_u64()
        .unwrap_or(available as u64) as u32)
        .clamp(1, available);
    let mut list = vec![];
    let mut add = |device: &str, threads, layers| {
        let c = Candidate {
            device: device.into(),
            threads,
            layers,
            cpu_experts: 0,
            cache: Cache::Auto,
            flash: true,
            advanced: Default::default(),
        };
        if !list.contains(&c) {
            list.push(c)
        }
    };
    let deep = opts.depth == Depth::Deep;
    if opts.device == "auto" || opts.device == "cpu" {
        add("cpu", cores, 0);
        if !layout.moe {
            add("cpu", (cores / 2).max(1), 0);
        }
        if deep && !layout.moe {
            add("cpu", available, 0);
            add("cpu", (cores * 3 / 4).max(1), 0);
        }
    }
    for d in probe["detected_devices"].as_array().into_iter().flatten() {
        let Some(device) = d["id"].as_str() else {
            continue;
        };
        if opts.device != device
            && !(opts.device == "auto"
                && (device.starts_with("Vulkan")
                    || device.starts_with("ROCm")
                    || device.starts_with("HIP")))
        {
            continue;
        }
        let Some(free) = free_bytes(
            d,
            opts.limits.drm_card,
            opts.limits.reserve_vram_mib.unwrap_or(1024),
        ) else {
            continue;
        };
        list.extend(layout.plan(device, cores, free, probe["expert_prefix"] == true, deep));
    }
    // GPU first: a much slower candidate is then dropped before the long context.
    list.sort_by_key(|c| c.layers == 0);
    list
}
struct Session<'a> {
    db: &'a Store,
    id: i64,
    ordinal: u32,
    activity: Vec<Value>,
    /// The last candidate failed, rather than being dropped for its speed.
    failed: bool,
    /// Placements tried only if every finalist fails on a long context.
    reserve: Vec<Candidate>,
    /// Placements that ran: bytes used on the card, then bytes left free on it.
    proven: Vec<(Candidate, u64, u64)>,
    /// Length of the measured answers, about six seconds of generation.
    tokens: u32,
    /// Estimated number of trials, for the progress bar.
    expected: u32,
    search: Search<'a>,
    prompts: Vec<(String, u32)>,
    trial: Option<(Candidate, crate::trial_server::Trial)>,
    /// Optional exploration must leave time for the winner's independent replay.
    budget_reserve: u64,
}
fn reference(metadata: &Value) -> Result<Option<Value>> {
    let mut reference: Value = serde_json::from_str(include_str!("../references/kaji-qwen4.json"))?;
    let Some(shards) = metadata["shards"].as_array() else {
        return Ok(None);
    };
    let hashes: Vec<_> = shards.iter().map(|s| &s["sha256"]).collect();
    if let Some(row) = reference["measurements"]
        .as_array()
        .and_then(|v| v.iter().find(|row| row["sha256"] == json!(hashes)))
        .cloned()
    {
        reference["measurement"] = row;
        return Ok(Some(reference));
    }
    Ok(None)
}
fn matches_answer(text: &str, expected: &Value) -> bool {
    let text = text.trim().trim_end_matches("[end of text]").trim();
    text.rfind('{')
        .and_then(|i| serde_json::from_str::<Value>(&text[i..]).ok())
        .as_ref()
        == Some(expected)
}
impl Session<'_> {
    fn fits_now(&mut self, c: &Candidate) -> Result<bool> {
        if self.trial.as_ref().is_some_and(|(active, _)| active == c) {
            // Its allocation is already reflected in free VRAM.
            return Ok(self.search.opts.limits.check().is_ok());
        }
        self.trial = None;
        if c.layers == 0 {
            return Ok(true);
        }
        let s = &self.search;
        let devices = s.engine.devices()?;
        let Some(d) = devices.iter().find(|d| d["id"] == c.device) else {
            return Ok(false);
        };
        let card = s.opts.limits.drm_card;
        // A measure of this placement is worth more than the estimate.
        if let Some((_, used, _)) = self.proven.iter().find(|(x, ..)| x == c) {
            return Ok(
                available_bytes(d, card).is_some_and(|free| free >= used + (self.margin() << 20))
            );
        }
        Ok(free_bytes(d, card, self.margin()).is_some_and(|free| s.layout.fits(c, free)))
    }
    /// Card memory left to the rest of the system, in MiB.
    fn margin(&self) -> u64 {
        self.search.opts.limits.reserve_vram_mib.unwrap_or(1024)
    }
    /// The initial estimate is careful. Use the space that a run of this placement left free.
    fn grown(&mut self, c: &Candidate) -> Result<Option<(Candidate, f64)>> {
        let spare = (self.margin() + 512) << 20;
        let Some(next) = self
            .proven
            .iter()
            .find(|(x, ..)| x == c)
            .and_then(|(_, used, free)| {
                self.search
                    .layout
                    .grow(c, *used, free.saturating_sub(spare))
            })
        else {
            return Ok(None);
        };
        if self.proven.iter().any(|(x, ..)| x == &next) {
            return Ok(None);
        }
        let Some([_, speed]) = self.test(&next, 0, "screen")? else {
            return Ok(None);
        };
        Ok(self.fits_now(&next)?.then_some((next, speed)))
    }
    // A matched protocol is replayed only after ranking. Baseline settings never seed the search.
    fn replay(&mut self, c: &Candidate) -> Result<Option<Value>> {
        let s = &self.search;
        let Some(base) = s.baseline.as_ref() else {
            return Ok(Some(Value::Null));
        };
        let mut m = s.monitor();
        let request = Request {
            path: &s.opts.model,
            device: &c.device,
            prompt: base["prompt"].as_str().ok_or("référence invalide")?,
            context: serde_json::from_value(base["context"].clone())?,
            tokens: serde_json::from_value(base["tokens"].clone())?,
            timeout: s.remaining()?,
            tuning: Some((c, false)),
        };
        self.trial = None;
        let output = if c.advanced.strict {
            crate::trial_server::Trial::spawn(s.engine, &request, m.limits)
                .and_then(|mut trial| trial.measure(&request, &mut m))
        } else {
            s.engine.generate(request, &s.probe, Some(&mut m))
        };
        let result = output.and_then(|out| {
            if !matches_answer(out["text"].as_str().unwrap_or_default(), &base["expected"]) {
                return Err("réponse finale incorrecte ou incomplète".into());
            }
            let count = measurement(&m.timings, "prompt eval time").and_then(|v| v.1);
            let original = &base["measurement"];
            if count.is_none() || json!(count) != original["prompt_tokens"] {
                return Err("longueur du prompt de référence différente".into());
            }
            let [prompt, decode] = rates(&m.timings)?;
            let previous = original["decode_tps"]
                .as_f64()
                .ok_or("référence sans débit")?;
            Ok(json!({
                "quant":original["quant"],"decode_tps":decode,"prompt_tps":prompt,
                "reference_tps":previous,"delta_percent":100.*(decode/previous-1.),
                "replay_transport":if c.advanced.strict{"server"}else{"completion"},
                "known_answer_passed":true,"reference_context":base["context"]
            }))
        });
        let mut data = json!({"stage":"reference","candidate":c.json(),"raw":m.timings,"activity":m.activity(),"samples":m.samples});
        match &result {
            Ok(report) => data["result"] = report.clone(),
            Err(e) => data["error"] = json!(e.to_string()),
        }
        self.db.record(self.id, self.ordinal, data)?;
        self.ordinal += 1;
        s.remaining()?;
        Ok(result.ok())
    }
    fn screen(
        &mut self,
        initial: Vec<Candidate>,
        rejected: &mut Vec<Value>,
    ) -> Result<Vec<Candidate>> {
        let mut queue = initial;
        let deep = self.search.opts.depth == Depth::Deep;
        let mut valid = vec![];
        let mut step = (self.search.layout.blocks() / 4).max(1);
        let mut last = false;
        loop {
            for c in queue.drain(..) {
                let mut next = self.fits_now(&c)?.then(|| c.clone());
                let mut found = false;
                while let Some(c) = next {
                    if let Some([_, speed]) = self.test(&c, 0, "screen")? {
                        valid.push((c, speed));
                        found = true;
                        break;
                    }
                    next = c.without_flash();
                }
                if !found {
                    rejected.push(c.json());
                }
            }
            if last {
                break;
            }
            valid.sort_by(|a, b| b.1.total_cmp(&a.1));
            let Some((best, _)) = valid.iter().find(|(c, _)| c.layers > 0) else {
                break;
            };
            let mut add = |c: Candidate| {
                if !valid.iter().any(|(x, _)| x == &c)
                    && !rejected.contains(&c.json())
                    && !queue.contains(&c)
                {
                    queue.push(c)
                }
            };
            for n in [best.layers.saturating_sub(step), best.layers + step] {
                if n > 0 && n <= self.search.layout.blocks() + 1 {
                    add(Candidate {
                        layers: n,
                        ..best.clone()
                    })
                }
            }
            if best.cpu_experts > 0 {
                for n in [
                    best.cpu_experts.saturating_sub(step),
                    best.cpu_experts + step,
                ] {
                    if n <= self.search.layout.blocks() {
                        add(Candidate {
                            cpu_experts: n,
                            ..best.clone()
                        })
                    }
                }
            }
            // Below two layers, differences are measurement noise.
            last = step <= 2 || !deep;
            if last && self.search.probe["kv_host"] == true {
                add(Candidate {
                    cache: Cache::Host,
                    ..best.clone()
                })
            }
            step = (step / 2).max(1);
        }
        valid.sort_by(|a, b| b.1.total_cmp(&a.1));
        // Fastest so far, then every layer on the card with experts in memory: the better one
        // may change once the card is full, and the second one holds up better in long contexts.
        let blocks = self.search.layout.blocks();
        for full in [false, true] {
            let best = valid
                .iter()
                .find(|(c, _)| c.layers > 0 && (!full || c.layers > blocks && c.cpu_experts > 0))
                .map(|(c, _)| c.clone());
            if let Some(best) = best {
                valid.extend(self.grown(&best)?);
            }
        }
        valid.sort_by(|a, b| b.1.total_cmp(&a.1));
        let mut finalists = finalists(&valid, self.search.layout.blocks());
        self.reserve = valid
            .iter()
            .map(|(c, _)| c.clone())
            .filter(|c| !finalists.contains(c))
            .take(3)
            .collect();
        // Keep a matched pair for the long-context cache comparison.
        let fastest = valid.first().map_or(0., |v| v.1);
        if let Some((host, _)) = valid
            .iter()
            .find(|(c, speed)| c.cache == Cache::Host && *speed >= 0.6 * fastest)
        {
            for cache in [Cache::Auto, Cache::Host] {
                let c = Candidate {
                    cache,
                    ..host.clone()
                };
                if !finalists.contains(&c) {
                    finalists.push(c)
                }
            }
        }
        Ok(finalists)
    }

    fn test(&mut self, c: &Candidate, index: usize, stage: &str) -> Result<Option<[f64; 2]>> {
        let s = &self.search;
        let (prompt, expected) = &self.prompts[index];
        let tokens = match stage {
            "measurement" => self.tokens,
            "screen" => 128,
            _ => 64,
        }
        .min(room(s.opts.context));
        let mut m = s.monitor();
        if s.opts.progress {
            eprintln!(
                "{}",
                json!({"stage":stage,"trial":self.ordinal+1,"expected":self.expected.max(self.ordinal+2),"parameters":c.json(),"prompt":expected})
            );
        }
        let now = Instant::now();
        let request = Request {
            path: &s.opts.model,
            device: &c.device,
            prompt,
            context: s.opts.context,
            tokens,
            timeout: s.remaining()?.saturating_sub(self.budget_reserve).max(1),
            tuning: Some((c, true)),
        };
        let output = if c.advanced.strict {
            let result = (|| -> Result<Value> {
                if self.trial.as_ref().is_none_or(|(active, _)| active != c) {
                    self.trial = None;
                    self.trial = Some((
                        c.clone(),
                        crate::trial_server::Trial::spawn(s.engine, &request, m.limits)?,
                    ));
                }
                self.trial.as_mut().unwrap().1.measure(&request, &mut m)
            })();
            if result.is_err() {
                self.trial = None;
            }
            result
        } else {
            s.engine.generate(request, &s.probe, Some(&mut m))
        };
        let mut data = json!({"candidate":c.json(),"stage":stage,"warmup":stage=="warmup","prompt_tokens":expected,"tokens":tokens,"wall_ms":now.elapsed().as_millis(),"activity":m.activity(),"raw":m.timings,"samples":m.samples,"first_output_ms":m.first_output_ms});
        let outcome=output.and_then(|out|{
            let prompt=measurement(&m.timings,"prompt eval time").and_then(|v|v.1);
            let decode=measurement(&m.timings,"eval time").and_then(|v|v.1);
            if c.advanced.strict {
                if prompt.is_none_or(|p|p.abs_diff(*expected)>1) || decode!=Some(tokens){
                    return Err(format!("compteurs incompatibles : prompt {prompt:?}/{expected}, génération {decode:?}/{tokens}").into())
                }
                for k in ["load_ms","drafted","accepted","draft_acceptance","timings"] {data[k]=out[k].clone();}
            } else if prompt!=Some(*expected)||decode!=Some(tokens-1){
                return Err("nombre de tokens inattendu".into())
            }
            rates(&m.timings)
        });
        let result = match outcome {
            Ok([p, g]) => {
                data["prompt_tps"] = json!(p);
                data["decode_tps"] = json!(g);
                if let Some((used, free)) = footprint(&m.samples)
                    .filter(|_| c.layers > 0 && (!c.advanced.strict || !data["load_ms"].is_null()))
                {
                    self.proven.retain(|(x, ..)| x != c);
                    self.proven.push((c.clone(), used, free));
                }
                Some([p, g])
            }
            Err(e) => {
                data["error"] = json!(e.to_string());
                None
            }
        };
        if s.opts.progress {
            eprintln!(
                "{}",
                json!({"stage":"result","trial":self.ordinal+1,"parameters":c.json(),"prompt":expected,"decode_tps":data["decode_tps"],"prompt_tps":data["prompt_tps"]})
            );
        }
        if matches!(stage, "measurement" | "screen" | "warmup" | "validation") {
            let peak_rss = m
                .samples
                .iter()
                .filter_map(|s| s["rss_high_water_kib"].as_u64())
                .max();
            let min_free = m
                .samples
                .iter()
                .filter_map(|s| s["free_vram_estimate_bytes"].as_object())
                .flat_map(|cards| cards.values())
                .filter_map(Value::as_u64)
                .min();
            self.activity.push(json!({"candidate":c.json(),"stage":stage,"prompt_tokens":expected,"decode_tps":data["decode_tps"],"prompt_tps":data["prompt_tps"],"activity":data["activity"],"wall_ms":data["wall_ms"],
                "error":data["error"],"load_ms":data["load_ms"],"first_output_ms":data["first_output_ms"],"draft_acceptance":data["draft_acceptance"],
                "peak_rss_kib":peak_rss,"minimum_free_vram_bytes":min_free}));
        }
        self.db.record(self.id, self.ordinal, data)?;
        self.ordinal += 1;
        s.remaining()?;
        Ok(result)
    }
    fn evaluate(
        &mut self,
        c: &Candidate,
        passed: &[(Candidate, [f64; 3])],
    ) -> Result<Option<[f64; 3]>> {
        self.failed = true;
        let Some(warmup) = self.test(c, 0, "warmup")? else {
            return Ok(None);
        };
        self.failed = false;
        self.tokens = if c.advanced.strict {
            128
        } else {
            ((warmup[1] * 6.) as u32).clamp(32, TOKENS)
        };
        if hopeless(warmup, passed) {
            return Ok(None);
        }
        let mut pp = vec![];
        let mut generation = vec![];
        for i in 0..self.prompts.len() {
            let mut decode = vec![];
            for _ in 0..if self.search.opts.depth == Depth::Deep {
                2
            } else {
                1
            } {
                let Some([p, g]) = self.test(c, i, "measurement")? else {
                    self.failed = true;
                    return Ok(None);
                };
                pp.push(p);
                decode.push(g);
            }
            generation.push(median(decode));
        }
        Ok(Some([
            generation[0],
            *generation.last().unwrap(),
            median(pp),
        ]))
    }
    /// A dense model split between card and CPU: try more layers on the card first.
    fn fill(&mut self, mut candidates: Vec<Candidate>) -> Result<Vec<Candidate>> {
        let Some(first) = candidates
            .first()
            .filter(|c| c.layers > 0 && c.layers <= self.search.layout.blocks())
            .cloned()
        else {
            return Ok(candidates);
        };
        if let Some([_, speed]) = self.test(&first, 0, "screen")? {
            if let Some((more, faster)) = self.grown(&first)? {
                if faster > speed {
                    candidates[0] = more;
                    self.reserve.push(first);
                }
            }
        }
        Ok(candidates)
    }
    fn advanced_variants(&mut self, base: &Candidate) -> Vec<Candidate> {
        let s = &self.search;
        let f = &s.features;
        let deep = s.opts.depth == Depth::Deep;
        let mut variants = Vec::new();
        let mut mtp = base.clone();
        if s.mtp && f["mtp"] == true {
            mtp.advanced.draft = Some("mtp".into());
            mtp.advanced.draft_tokens = Some(2);
            variants.push(mtp.clone());
        } else if deep && f["ngram"] == true {
            let mut n = base.clone();
            n.advanced.draft = Some("ngram".into());
            variants.push(n);
        }
        if base.layers > 0
            && s.layout.moe
            && f["expert_cache"] == true
            && s.probe["expert_prefix"] == true
        {
            let mut hybrid = base.clone();
            let first = s.layout.blocks().saturating_sub(base.layers);
            hybrid.cpu_experts = hybrid.cpu_experts.max((first + 4).min(s.layout.blocks()));
            if hybrid.cpu_experts > first {
                let free = self
                    .proven
                    .iter()
                    .find(|(c, ..)| c == base)
                    .map_or(0, |(_, _, free)| *free >> 20);
                let cache = free.saturating_sub(self.margin() + 256).clamp(128, 512) as u32;
                hybrid.advanced.expert_cache = Some(cache);
                variants.push(hybrid.clone());
                if mtp.advanced.draft.is_some() {
                    hybrid.advanced.draft = mtp.advanced.draft.clone();
                    hybrid.advanced.draft_tokens = mtp.advanced.draft_tokens;
                    variants.push(hybrid.clone());
                    if deep && hybrid.cpu_experts < s.layout.blocks() {
                        hybrid.cpu_experts = (hybrid.cpu_experts + 2).min(s.layout.blocks());
                        variants.push(hybrid);
                    }
                }
            }
        }
        if f["batch"] == true && (deep || !s.layout.moe) {
            let mut c = base.clone();
            c.advanced.batch = Some(if s.opts.context >= 4096 { 2048 } else { 512 });
            c.advanced.ubatch = Some(if base.layers > 0 { 256 } else { 128 });
            variants.push(c);
        }
        if deep {
            if base.flash && s.opts.context >= 4096 && f["kv_q8"] == true {
                let mut c = base.clone();
                c.advanced.kv_type = Some("q8_0".into());
                variants.push(c);
            }
            let mut c = base.clone();
            let available = std::thread::available_parallelism().map_or(1, |n| n.get() as u32);
            if f["batch_threads"] == true && base.threads != available {
                c.advanced.batch_threads = Some(available);
                variants.push(c);
            }
            if f["affinity"] == true && base.layers <= s.layout.blocks() {
                if let Some(mask) = crate::advanced::physical_mask(base.threads) {
                    let mut c = base.clone();
                    c.advanced.cpu_mask = Some(mask);
                    variants.push(c);
                }
            }
            if base.layers > 0 && f["op_offload"] == true {
                let mut c = base.clone();
                c.advanced.no_op_offload = true;
                variants.push(c);
            }
            if f["load_mode"] == true && base.layers > 0 && base.cpu_experts > 0 {
                let mut c = base.clone();
                c.advanced.load_mode = Some("none".into());
                variants.push(c);
            }
        }
        variants
    }
    fn rank(&mut self, candidates: Vec<Candidate>) -> Result<Value> {
        let mut passed = vec![];
        let mut rejected = vec![];
        let deep = self.search.opts.depth == Depth::Deep;
        let each = 1 + self.prompts.len() as u32 * if deep { 2 } else { 1 };
        let candidates = if self.search.layout.moe {
            self.expected = candidates.len() as u32 + if deep { 12 } else { 6 } + each + 1;
            self.screen(candidates, &mut rejected)?
        } else {
            self.expected = candidates.len() as u32 + 2 + each;
            self.fill(candidates)?
        };
        // Slower devices are usually dropped right after their warmup.
        self.expected = self.ordinal + each + candidates.len() as u32;
        let mut queue = std::collections::VecDeque::from(candidates);
        loop {
            let Some(c) = queue.pop_front() else {
                if passed.is_empty() && !self.reserve.is_empty() {
                    queue.extend(self.reserve.drain(..));
                    continue;
                }
                break;
            };
            if !self.fits_now(&c)? {
                rejected.push(c.json());
                continue;
            }
            match self.evaluate(&c, &passed)? {
                Some(metrics) => passed.push((c, metrics)),
                None => {
                    rejected.push(c.json());
                    // A driver crash with flash attention should not send the model to the CPU.
                    if let Some(c) = c.without_flash().filter(|_| self.failed) {
                        if !queue.contains(&c) {
                            queue.push_front(c)
                        }
                    }
                }
            }
        }
        let mut current_reference = Value::Null;
        if !self.search.features.is_null() && !passed.is_empty() {
            self.budget_reserve = if deep { 45 } else { 20 };
            let maxima = passed.iter().fold([0.0f64; 3], |mut m, (_, rate)| {
                for i in 0..3 {
                    m[i] = m[i].max(rate[i]);
                }
                m
            });
            let (base, reference) = passed
                .iter()
                .max_by(|a, b| balanced(a.1, maxima).total_cmp(&balanced(b.1, maxima)))
                .unwrap()
                .clone();
            current_reference = json!({"parameters":base.json(),"short_decode_tps":reference[0],"long_decode_tps":reference[1],"prompt_tps":reference[2]});
            let variants = self.advanced_variants(&base);
            self.expected = self.ordinal + variants.len() as u32 + each * 2 + 1;
            let mut competitive = Vec::new();
            for c in variants {
                if self.search.remaining()? < if deep { 90 } else { 30 } {
                    break;
                }
                if !self.fits_now(&c)? {
                    rejected.push(c.json());
                    continue;
                }
                if let Some([p, g]) = self.test(&c, 0, "screen")? {
                    if g >= reference[0] * 0.72 {
                        competitive.push((c, g / reference[0] * 0.8 + p / reference[2] * 0.2));
                    }
                } else {
                    rejected.push(c.json());
                }
            }
            competitive.sort_by(|a, b| b.1.total_cmp(&a.1));
            for (c, _) in competitive.into_iter().take(if deep { 3 } else { 2 }) {
                if self.search.remaining()? < if deep { 90 } else { 30 } {
                    break;
                }
                if let Some(rate) = self.evaluate(&c, &passed)? {
                    passed.push((c, rate));
                } else {
                    rejected.push(c.json());
                }
            }
            self.budget_reserve = 0;
        }
        let mut refine = deep && !self.search.layout.moe && self.search.features.is_null();
        // Recompute the normalization after adding or disqualifying a finalist.
        let (maxima, comparison) = loop {
            if passed.is_empty() {
                return Err("aucun candidat valide, consulter history".into());
            }
            let mut max = [0.0f64; 3];
            for (_, v) in &passed {
                for i in 0..3 {
                    max[i] = max[i].max(v[i]);
                }
            }
            passed.sort_by(|a, b| balanced(b.1, max).total_cmp(&balanced(a.1, max)));
            let best = &passed[0].0;
            // Threads barely matter once every layer is on the card.
            if refine && best.layers <= self.search.layout.blocks() {
                refine = false;
                let available = std::thread::available_parallelism().map_or(1, |n| n.get() as u32);
                let mut next = best.clone();
                let neighbors = [best.threads.saturating_sub(1), best.threads + 1];
                for threads in neighbors {
                    next.threads = threads;
                    if threads == 0
                        || threads > available
                        || passed.iter().any(|(c, _)| c == &next)
                        || rejected.contains(&next.json())
                    {
                        continue;
                    }
                    match self.evaluate(&next, &passed)? {
                        Some(v) => passed.push((next.clone(), v)),
                        None => rejected.push(next.json()),
                    }
                }
                continue;
            }
            // Independent replay at maximum fill, excluded from the measured medians.
            if self
                .test(best, self.prompts.len() - 1, "validation")?
                .is_some()
            {
                if let Some(comparison) = self.replay(best)? {
                    break (max, comparison);
                }
            }
            rejected.push(passed.remove(0).0.json());
        };
        let mut rows = vec![];
        for (c, v) in passed {
            let score = balanced(v, maxima);
            let partial = c.layers > 0 && c.layers <= self.search.layout.blocks();
            let params = c.json();
            let trials = self
                .activity
                .iter()
                .filter(|row| row["candidate"] == params && row["error"].is_null());
            let time = |key: &str, stage: Option<&str>| {
                let values = trials
                    .clone()
                    .filter(|r| stage.is_none_or(|s| r["stage"] == s))
                    .filter_map(|r| r[key].as_f64())
                    .collect::<Vec<_>>();
                (!values.is_empty()).then(|| median(values))
            };
            rows.push(json!({"parameters":params,"partial":partial,"sustained":true,"score":score,"short_decode_tps":v[0],"long_decode_tps":v[1],"prompt_tps":v[2],
                "load_ms":time("load_ms",None),"first_token_ms":time("first_output_ms",Some("measurement")),
                "draft_acceptance":time("draft_acceptance",Some("measurement")),
                "peak_rss_kib":trials.clone().filter_map(|r|r["peak_rss_kib"].as_u64()).max(),
                "minimum_free_vram_bytes":trials.filter_map(|r|r["minimum_free_vram_bytes"].as_u64()).min()}));
        }

        if let Some(base) = current_reference["short_decode_tps"].as_f64() {
            current_reference["short_gain_percent"] =
                json!(100. * (rows[0]["short_decode_tps"].as_f64().unwrap() / base - 1.));
            current_reference["long_gain_percent"] = json!(
                100. * (rows[0]["long_decode_tps"].as_f64().unwrap()
                    / current_reference["long_decode_tps"].as_f64().unwrap()
                    - 1.)
            );
        }
        Ok(json!({
            "id":self.id,"experimental":true,"objective":"balanced",
            "reference_comparison":comparison,
            "placement_reference":current_reference,"engine_options":self.search.features,
            "swap_comparisons":crate::monitor::swap_comparisons(&self.activity),
            "memory_performance":self.activity,
            "unavailable":["quality","energy_efficiency","memory_margin"],
            "effective_weights":{"short_decode":30./65.,"long_decode":25./65.,"prompt":10./65.},
            "prompt_tokens":self.prompts.iter().map(|p|p.1).collect::<Vec<_>>(),
            "winner":rows[0],"ranking":rows,"rejected":rejected
        }))
    }
}
/// Bytes taken on the busiest card during a run, and the least it had left.
fn footprint(samples: &[Value]) -> Option<(u64, u64)> {
    let cards = samples.first()?["free_vram_estimate_bytes"].as_object()?;
    cards
        .iter()
        .filter_map(|(card, before)| {
            let least = samples
                .iter()
                .filter_map(|s| s["free_vram_estimate_bytes"][card].as_u64())
                .min()?;
            Some((before.as_u64()?.saturating_sub(least), least))
        })
        .max()
        .filter(|(used, _)| *used > 0)
}
// Neighbours of the fastest placement only differ by noise: one of them is enough.
fn finalists(valid: &[(Candidate, f64)], blocks: u32) -> Vec<Candidate> {
    let Some((best, speed)) = valid.first() else {
        return vec![];
    };
    let near = (blocks / 10).max(2);
    let close = |a: &Candidate| {
        a.cache == best.cache
            && a.flash == best.flash
            && a.layers.abs_diff(best.layers) <= near
            && a.cpu_experts.abs_diff(best.cpu_experts) <= near
    };
    let second = valid
        .iter()
        .find(|(c, s)| c.cache == best.cache && !close(c) && *s >= 0.9 * speed);
    std::iter::once(best)
        .chain(second.map(|(c, _)| c))
        .cloned()
        .collect()
}
// Filling the context of a large model on CPU alone takes many minutes for a foregone result.
// Generation does not speed up as the context fills: the warmup bounds the score it could reach.
fn hopeless([prompt, decode]: [f64; 2], passed: &[(Candidate, [f64; 3])]) -> bool {
    let bound = [decode, decode, prompt];
    passed
        .iter()
        .any(|(_, v)| bound.iter().zip(v).all(|(a, b)| a <= b) && balanced(bound, *v) < 0.6)
}
fn balanced(v: [f64; 3], max: [f64; 3]) -> f64 {
    (30. * (v[0] / max[0]) + 25. * (v[1] / max[1]) + 10. * (v[2] / max[2])) / 65.
}
pub fn run(engine: &Llama, mut opts: Options) -> Result<Value> {
    let deep = opts.depth == Depth::Deep;
    let budget = opts.budget_seconds.unwrap_or(if deep { 5400 } else { 300 });
    opts.model = opts.model.canonicalize()?;
    let metadata = model::inspect(&opts.model, true)?;
    opts.model = model::entry(&metadata)?;
    let fields = &metadata["metadata"];
    let arch = fields["general.architecture"]
        .as_str()
        .ok_or("architecture inconnue")?;
    if fields[format!("{arch}.context_length")]
        .as_u64()
        .is_some_and(|v| v < opts.context as u64)
    {
        return Err("contexte supérieur à celui du GGUF".into());
    }
    let blocks = fields[format!("{arch}.block_count")]
        .as_u64()
        .filter(|v| (1..=4096).contains(v))
        .ok_or("nombre de couches inconnu")? as u32;
    let mut db = Store::open()?;
    let _lock = db.lock_benchmark()?;
    let probe = engine.probe()?;
    if probe["tuning"] != true {
        return Err("options d’optimisation absentes du moteur".into());
    }
    let hw = hardware::report();
    let layout = Layout::new(&metadata, blocks);
    let server = Llama(engine.0.with_file_name("llama-server"));
    let features = server
        .info("--version")
        .and_then(|v| {
            Ok(crate::advanced::server_options(
                &v,
                probe["version"].as_str().unwrap_or_default(),
                &server.info("--help")?,
            ))
        })
        .unwrap_or(Value::Null);
    let mut list = candidates(&opts, &probe, &hw, &layout);
    for c in &mut list {
        c.advanced.strict = !features.is_null();
    }
    let mtp = metadata["mtp"] == true;
    let ignored = json!({
        "MTP":if !mtp {Some("tenseurs MTP absents")} else if features["mtp"]!=true {Some("option serveur indisponible")} else {None},
        "cache experts":if !layout.moe {Some("modèle dense")} else if features["expert_cache"]!=true {Some("option serveur indisponible")} else {Some("testé seulement si experts CPU sur placement GPU")},
        "NUMA": "politique du système conservée ; stratégies multi-nœuds non validées",
        "affinité": "Deep explore un CPU autorisé par cœur physique si la topologie est disponible",
        "mlock": "écarté pour conserver les réserves et éviter de verrouiller la RAM",
        "draft externe":"exige un deuxième modèle",
        "KV q4":"écarté faute de validation de qualité",
        "options Deep":if deep{None}else{Some("KV q8, threads batch, offload opérations et mode de chargement réservés à Deep")}
    });
    if opts.progress {
        eprintln!(
            "{}",
            json!({"stage":"capabilities","available":features,"ignored":ignored})
        );
    }
    let baseline = reference(&metadata)?;
    let qwen = arch == "qwen4exp";
    if qwen && probe["reasoning"] != true {
        return Err("raisonnement non configurable".into());
    }
    if list.is_empty() {
        return Err("aucun candidat compatible avec le périphérique et la mémoire".into());
    }
    let stop = Arc::new(AtomicBool::new(false));
    for signal in [libc::SIGINT, libc::SIGTERM] {
        signal_hook::flag::register(signal, stop.clone())?;
    }
    let config = json!({
        "kind":"optimization","model":metadata,"hardware":hw,"engine":probe,
        "device":opts.device,"context":opts.context,"objective":opts.objective,
        "depth":if deep{"deep"}else{"quick"},"budget_seconds":budget,
        "seed":42,"tokens":TOKENS,"text":TEXT,"shinka":env!("CARGO_PKG_VERSION"),
        "reasoning":probe["reasoning"],"temperature":0,"server_options":features,"ignored_options":ignored,
        "limits":{"reserve_ram_mib":opts.limits.reserve_ram_mib,"drm_card":opts.limits.drm_card,
            "reserve_vram_mib":opts.limits.reserve_vram_mib,"max_as_mib":opts.limits.max_as_mib}
    });
    db.register(&metadata)?;
    let (id, _) = db.start(config, None)?;
    let search = Search {
        engine,
        opts: &opts,
        probe,
        stop: stop.clone(),
        layout,
        qwen,
        baseline,
        features,
        mtp,
        end: Instant::now() + Duration::from_secs(budget),
    };
    let result = search.prompts(deep).and_then(|prompts| {
        Session {
            db: &db,
            id,
            ordinal: 0,
            activity: vec![],
            failed: false,
            reserve: vec![],
            proven: vec![],
            tokens: TOKENS,
            expected: 1,
            search,
            prompts,
            trial: None,
            budget_reserve: 0,
        }
        .rank(list)
    });
    match result {
        Ok(mut report) => {
            report["ignored_options"] = ignored;
            db.finish(id, "completed", &report)?;
            Ok(report)
        }
        Err(e) => {
            db.finish(
                id,
                if stop.load(Ordering::Relaxed) {
                    "cancelled"
                } else {
                    "failed"
                },
                &json!({"error":e.to_string()}),
            )?;
            Err(format!("optimisation {id} : {e}").into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reference_requires_all_hashes_and_valid_answer() {
        let baseline: Value =
            serde_json::from_str(include_str!("../references/kaji-qwen4.json")).unwrap();
        let mut shards = json!([{"sha256":baseline["measurements"][0]["sha256"][0]},{"sha256":baseline["measurements"][0]["sha256"][1]}]);
        assert_eq!(
            reference(&json!({"shards":shards})).unwrap().unwrap()["measurement"]["decode_tps"],
            11.73
        );
        shards[1]["sha256"] = json!("changed");
        assert!(reference(&json!({"shards":shards})).unwrap().is_none());
        let expected = &baseline["expected"];
        assert!(matches_answer(
            &format!("prefix{expected} [end of text]"),
            expected
        ));
        assert!(!matches_answer(
            &format!("{expected} trailing text"),
            expected
        ));
        assert!(!matches_answer("{}", expected));
    }
    #[test]
    fn fills_fit_context() {
        assert_eq!(levels(16384, true), [512, 4096, 15018]);
        assert_eq!(levels(131072, true), [512, 4096, 15018]);
        for ctx in [256, 512, 1024, 2048, 4096, 8192, 16384, 131072] {
            for deep in [false, true] {
                let sizes = levels(ctx, deep);
                assert!(sizes.windows(2).all(|s| s[1] > s[0]));
                assert!(sizes.last().unwrap() + 3 + room(ctx) < ctx && room(ctx) >= 32);
            }
        }
    }
    #[test]
    fn measures_the_card_that_worked() {
        let sample = |a: u64, b: u64| json!({"free_vram_estimate_bytes":{"a":a,"b":b}});
        let samples = [sample(100, 900), sample(99, 300), sample(98, 350)];
        assert_eq!(footprint(&samples), Some((600, 300)));
        assert_eq!(footprint(&[sample(1, 2)]), None);
        assert_eq!(footprint(&[]), None);
    }
    #[test]
    fn drops_only_clearly_slower_candidates() {
        let c = Candidate {
            device: "Vulkan0".into(),
            threads: 8,
            layers: 33,
            cpu_experts: 0,
            cache: Cache::Auto,
            flash: true,
            advanced: Default::default(),
        };
        let passed = [(c, [60., 40., 900.])];
        assert!(hopeless([50., 6.], &passed));
        assert!(!hopeless([900., 30.], &passed));
        assert!(!hopeless([50., 45.], &passed));
        assert!(!hopeless([50., 6.], &[]));
    }
    #[test]
    fn neighbours_are_measured_once() {
        // Placements and speeds recorded on an RX 7800 XT with Qwen4 35B.
        let valid: Vec<_> = [
            (42, 14, 45.5),
            (41, 15, 43.4),
            (42, 16, 41.9),
            (42, 17, 41.5),
            (42, 19, 40.5),
            (37, 17, 36.6),
        ]
        .map(|(layers, cpu_experts, speed)| {
            let c = Candidate {
                device: "Vulkan0".into(),
                threads: 8,
                layers,
                cpu_experts,
                cache: Cache::Auto,
                flash: true,
                advanced: Default::default(),
            };
            (c, speed)
        })
        .into();
        assert_eq!(finalists(&valid, 41), [valid[0].0.clone()]);
        let mut close = valid.clone();
        close[5].1 = 45.;
        assert_eq!(finalists(&close, 41).len(), 2);
        assert!(finalists(&[], 41).is_empty());
    }
    #[test]
    fn balanced_rewards_long_context() {
        let max = [100., 100., 100.];
        assert_eq!(balanced(max, max), 1.);
        assert!(balanced([80., 100., 100.], max) > balanced([100., 30., 100.], max));
    }
}
