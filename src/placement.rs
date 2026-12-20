use serde_json::{json, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cache {
    Auto,
    Host,
    Q8Key,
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
}
impl Candidate {
    pub fn without_flash(&self) -> Option<Self> {
        (self.layers > 0 && self.flash).then(|| Self {
            flash: false,
            ..self.clone()
        })
    }
    pub fn json(&self) -> Value {
        json!({"device":self.device,"threads":self.threads,"gpu_layers":self.layers,"cpu_expert_prefix":self.cpu_experts,"flash_attention":self.flash,
"kv":match self.cache{Cache::Auto=>"f16",Cache::Host=>"f16_cpu",Cache::Q8Key=>"q8_0_k_f16_v"}})
    }
}

// llama.cpp offloads the last N transformer blocks. The output layer is separate.
pub struct Layout {
    weights: Vec<[u64; 2]>,
    output: u64,
    pub moe: bool,
    pub can_q8: bool,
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
        let fields = &model["metadata"];
        let arch = fields["general.architecture"].as_str().unwrap_or_default();
        let dim = |key: &str| fields[format!("{arch}.{key}")].as_u64();
        let key_length = dim("attention.key_length")
            .or_else(|| dim("embedding_length")?.checked_div(dim("attention.head_count")?));
        Self {
            can_q8: key_length.is_some_and(|n| n > 0 && n % 32 == 0),
            weights,
            output: model["output_bytes"].as_u64().unwrap_or(0),
            moe: model["expert_tensor_count"].as_u64().unwrap_or(0) > 0,
        }
    }
    pub fn blocks(&self) -> u32 {
        self.weights.len() as u32
    }
    pub fn fits(&self, c: &Candidate, free: u64) -> bool {
        let layers = c.layers;
        if layers == 0 || layers > self.blocks() + 1 || c.cpu_experts > self.blocks() {
            return false;
        }
        let start = self.blocks().saturating_sub(layers);
        if c.cpu_experts > 0 && c.cpu_experts <= start {
            return false;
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
        need <= free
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

pub fn free_bytes(d: &Value, card: Option<u32>, reserve: u64) -> Option<u64> {
    let reported = d["description"]
        .as_str()?
        .split_once(" MiB, ")?
        .1
        .split_whitespace()
        .next()?
        .parse::<u64>()
        .ok()?
        .checked_mul(1 << 20)?;
    let available = if let Some(card) = card {
        let root = format!("/sys/class/drm/card{card}/device");
        let total = crate::hardware::number(format!("{root}/mem_info_vram_total"))?;
        let used = crate::hardware::number(format!("{root}/mem_info_vram_used"))?;
        reported.min(total.saturating_sub(used))
    } else {
        reported
    };
    // Leave additional space for KV, graph buffers and transient allocations.
    Some(available.saturating_sub(reserve << 20) / 10 * 9)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn separates_experts_and_backbone() {
        let l = Layout {
            weights: vec![[1, 9]; 8],
            output: 4,
            moe: true,
            can_q8: true,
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
