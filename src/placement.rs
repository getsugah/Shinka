use serde_json::{json, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cache {
    Auto,
    Host,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub device: String,
    pub threads: u32,
    pub layers: u32,
    pub cpu_experts: u32,
    pub cache: Cache,
    /// Faster, but some GPU drivers crash while compiling its shaders.
    pub flash: bool,
    pub advanced: crate::advanced::Advanced,
}
impl Candidate {
    pub fn without_flash(&self) -> Option<Self> {
        (self.layers > 0 && self.flash).then(|| Self {
            flash: false,
            advanced: crate::advanced::Advanced {
                kv_type: None,
                ..self.advanced.clone()
            },
            ..self.clone()
        })
    }
    pub fn json(&self) -> Value {
        json!({"device":self.device,"threads":self.threads,"gpu_layers":self.layers,"cpu_expert_prefix":self.cpu_experts,"flash_attention":self.flash,"advanced":self.advanced,
"kv":match self.cache{Cache::Auto=>"f16",Cache::Host=>"f16_cpu"}})
    }
}

// llama.cpp offloads the last N transformer blocks. The output layer is separate.
pub struct Layout {
    weights: Vec<[u64; 2]>,
    output: u64,
    pub moe: bool,
}
impl Layout {
    pub fn new(model: &Value, blocks: u32) -> Self {
        let fallback = model["bytes"]
            .as_u64()
            .unwrap_or_default()
            .div_ceil(blocks as u64);
        let weights = (0..blocks)
            .map(|i| {
                let row = &model["layer_bytes"][i.to_string()];
                [
                    row[0].as_u64().unwrap_or(fallback),
                    row[1].as_u64().unwrap_or(0),
                ]
            })
            .collect();
        Self {
            weights,
            output: model["output_bytes"].as_u64().unwrap_or(0),
            moe: model["expert_tensor_count"].as_u64().unwrap_or(0) > 0,
        }
    }
    pub fn blocks(&self) -> u32 {
        self.weights.len() as u32
    }
    /// Weights placed on the card, or nothing if the placement is meaningless.
    fn weight(&self, c: &Candidate) -> Option<u64> {
        let layers = c.layers;
        if layers == 0 || layers > self.blocks() + 1 || c.cpu_experts > self.blocks() {
            return None;
        }
        let start = self.blocks().saturating_sub(layers);
        if c.cpu_experts > 0 && c.cpu_experts <= start {
            return None;
        }
        let mut need = if layers > self.blocks() {
            self.output
        } else {
            0
        };
        for (i, [base, expert]) in self.weights.iter().enumerate().skip(start as usize) {
            need += base;
            if i >= c.cpu_experts as usize {
                need += expert
            }
        }
        Some(need + (u64::from(c.advanced.expert_cache.unwrap_or(0)) << 20))
    }
    pub fn fits(&self, c: &Candidate, free: u64) -> bool {
        self.weight(c).is_some_and(|need| need <= free)
    }
    /// Move more weights to the card, from what a run of `c` really used and left free.
    pub fn grow(&self, c: &Candidate, used: u64, spare: u64) -> Option<Candidate> {
        let weight = self.weight(c)?;
        // Context and buffers, spread over the layers: what one more layer may bring.
        let extra = used.saturating_sub(weight) / c.layers as u64;
        let mut best = None;
        let mut next = c.clone();
        loop {
            if next.cpu_experts > 0 {
                next.cpu_experts -= 1;
                if next.cpu_experts <= self.blocks().saturating_sub(next.layers) {
                    next.cpu_experts = 0;
                }
            } else {
                next.layers += 1;
            }
            let Some(need) = self.weight(&next) else {
                break;
            };
            let added = (next.layers - c.layers) as u64 * extra;
            if need.saturating_sub(weight) + added > spare {
                break;
            }
            best = Some(next.clone());
        }
        best
    }
    pub fn plan(
        &self,
        device: &str,
        threads: u32,
        free: u64,
        can_place: bool,
        deep: bool,
    ) -> Vec<Candidate> {
        let mut list = vec![];
        let mut push = |c: Candidate| {
            if self.fits(&c, free) && !list.contains(&c) {
                list.push(c)
            }
        };
        let n = self.blocks();
        let mut c = Candidate {
            device: device.into(),
            threads,
            layers: n + 1,
            cpu_experts: 0,
            cache: Cache::Auto,
            flash: true,
            advanced: Default::default(),
        };
        while c.layers > 0 && !self.fits(&c, free) {
            c.layers -= 1
        }
        push(c.clone());
        let top = c.layers;
        if top > 1 && (deep || self.moe) {
            c.layers = top.div_ceil(2);
            push(c.clone())
        }
        if self.moe && can_place {
            c.layers = n + 1;
            c.cpu_experts = n;
            while c.layers > 0 && !self.fits(&c, free) {
                c.layers -= 1
            }
            push(c.clone());
            if c.layers > 0 {
                while c.cpu_experts > 0 {
                    let mut next = c.clone();
                    next.cpu_experts -= 1;
                    if !self.fits(&next, free) {
                        break;
                    }
                    c = next;
                }
                push(c.clone());
                if deep {
                    c.cpu_experts = (n + c.cpu_experts).div_ceil(2);
                    push(c)
                }
            }
        }
        list
    }
}

/// How the layers of a tuned model are shared, by weight. Tables outside the layers, which are
/// only looked up, are left out.
pub fn split(model: &Value, parameters: &Value) -> Option<Value> {
    let fields = &model["metadata"];
    let arch = fields["general.architecture"].as_str()?;
    let blocks = fields[format!("{arch}.block_count")]
        .as_u64()
        .filter(|n| (1..=4096).contains(n))? as u32;
    let layout = Layout::new(model, blocks);
    let number = |key: &str| parameters[key].as_u64().map(|n| n as u32);
    let placed = Candidate {
        device: String::new(),
        threads: 1,
        layers: number("gpu_layers")?,
        cpu_experts: number("cpu_expert_prefix").unwrap_or(0),
        cache: Cache::Auto,
        flash: true,
        advanced: Default::default(),
    };
    let all = layout.weight(&Candidate {
        layers: blocks + 1,
        cpu_experts: 0,
        ..placed.clone()
    })?;
    let card = if placed.layers == 0 {
        0
    } else {
        layout.weight(&placed)?
    };
    let start = blocks.saturating_sub(placed.layers);
    Some(
        json!({"layers":blocks,"card_layers":placed.layers.min(blocks),
        "memory_experts":placed.cpu_experts.saturating_sub(start),
        "card_share":card as f64 / all.max(1) as f64}),
    )
}

pub fn available_bytes(d: &Value, card: Option<u32>) -> Option<u64> {
    let reported = d["description"]
        .as_str()?
        .split_once(" MiB, ")?
        .1
        .split_whitespace()
        .next()?
        .parse::<u64>()
        .ok()?
        .checked_mul(1 << 20)?;
    if let Some(card) = card {
        let root = format!("/sys/class/drm/card{card}/device");
        let total = crate::hardware::number(format!("{root}/mem_info_vram_total"))?;
        let used = crate::hardware::number(format!("{root}/mem_info_vram_used"))?;
        Some(reported.min(total.saturating_sub(used)))
    } else {
        Some(reported)
    }
}
pub fn free_bytes(d: &Value, card: Option<u32>, reserve: u64) -> Option<u64> {
    // Leave additional space for KV, graph buffers and transient allocations.
    Some(available_bytes(d, card)?.saturating_sub(reserve << 20) / 10 * 9)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn describes_the_split() {
        let model = json!({"metadata":{"general.architecture":"x","x.block_count":4},
            "layer_bytes":{"0":[10,30],"1":[10,30],"2":[10,30],"3":[10,30]},
            "output_bytes":40,"expert_tensor_count":4,"bytes":900});
        let share = |layers, experts| {
            let s = split(
                &model,
                &json!({"gpu_layers":layers,"cpu_expert_prefix":experts}),
            )
            .unwrap();
            (
                (s["card_share"].as_f64().unwrap() * 100.) as u32,
                s["card_layers"].as_u64().unwrap(),
                s["memory_experts"].as_u64().unwrap(),
            )
        };
        assert_eq!(share(5, 0), (100, 4, 0));
        assert_eq!(share(5, 2), (70, 4, 2));
        assert_eq!(share(3, 2), (45, 3, 1));
        assert_eq!(share(0, 0), (0, 0, 0));
        assert!(split(&json!({}), &json!({"gpu_layers":1})).is_none());
    }
    #[test]
    fn grows_into_measured_space() {
        let c = |layers, cpu_experts| Candidate {
            device: "Vulkan0".into(),
            threads: 8,
            layers,
            cpu_experts,
            cache: Cache::Auto,
            flash: true,
            advanced: Default::default(),
        };
        let moe = Layout {
            weights: vec![[1, 9]; 8],
            output: 4,
            moe: true,
        };
        assert_eq!(moe.grow(&c(9, 6), 40, 20), Some(c(9, 4)));
        assert_eq!(moe.grow(&c(9, 6), 40, 8), None);
        assert_eq!(moe.grow(&c(9, 6), 40, 500), Some(c(9, 0)));
        // Experts of the only layers left on the CPU side are not a prefix any more.
        assert_eq!(moe.grow(&c(4, 5), 40, 9), Some(c(4, 0)));
        let dense = Layout {
            weights: vec![[10, 0]; 8],
            output: 4,
            moe: false,
        };
        // 40 of weights, 20 of context: each new layer costs 15.
        assert_eq!(dense.grow(&c(4, 0), 60, 31), Some(c(6, 0)));
        assert_eq!(dense.grow(&c(9, 0), 100, 500), None);
    }
    #[test]
    fn separates_experts_and_backbone() {
        let l = Layout {
            weights: vec![[1, 9]; 8],
            output: 4,
            moe: true,
        };
        let list = l.plan("Vulkan3", 6, 32, true, true);
        assert!(list.iter().all(|c| l.fits(c, 32)));
        assert!(list.iter().any(|c| c.layers == 3 && c.cpu_experts == 0));
        assert!(list.iter().any(|c| c.layers == 9 && c.cpu_experts == 6));
        assert!(list.iter().any(|c| c.layers == 9 && c.cpu_experts == 8));
        assert!(l
            .plan("Vulkan3", 6, 32, false, true)
            .iter()
            .all(|c| c.cpu_experts == 0));
    }
}
