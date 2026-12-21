use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Advanced {
    pub strict: bool,
    pub draft: Option<String>,
    pub draft_tokens: Option<u32>,
    pub expert_cache: Option<u32>,
    pub kv_type: Option<String>,
    pub batch: Option<u32>,
    pub ubatch: Option<u32>,
    pub batch_threads: Option<u32>,
    pub load_mode: Option<String>,
    pub no_op_offload: bool,
    pub cpu_mask: Option<String>,
}
impl Advanced {
    pub fn args(&self) -> Vec<String> {
        let mut args = Vec::new();
        let mut add = |flag: &str, value: &str| args.extend([flag.into(), value.into()]);
        if self.strict {
            add("--fit", "off");
        }
        if let Some(v) = &self.kv_type {
            add("--cache-type-k", v);
            add("--cache-type-v", v);
        }
        if let Some(v) = &self.load_mode {
            add("--load-mode", v);
        }
        if let Some(mask) = &self.cpu_mask {
            add("--cpu-mask", mask);
            add("--cpu-strict", "1");
        }
        for (flag, value) in [
            ("--batch-size", self.batch),
            ("--ubatch-size", self.ubatch),
            ("--threads-batch", self.batch_threads),
            ("--moe-cache-mib", self.expert_cache.filter(|n| *n > 0)),
            (
                "--spec-draft-n-max",
                self.draft_tokens
                    .filter(|_| self.draft.as_deref() == Some("mtp")),
            ),
        ] {
            if let Some(n) = value {
                add(flag, &n.to_string());
            }
        }
        match self.draft.as_deref() {
            Some("mtp") => add("--spec-type", "draft-mtp"),
            Some("ngram") => add("--spec-type", "ngram-simple"),
            Some("none") => add("--spec-type", "none"),
            _ => (),
        }
        if self.no_op_offload {
            args.push("--no-op-offload".into());
        }
        args
    }
}

pub fn server_options(version: &str, completion_version: &str, help: &str) -> Value {
    let has = |flag: &str| {
        help.split(|c: char| c.is_whitespace() || c == ',')
            .any(|word| word == flag)
    };
    if version != completion_version
        || ![
            "--fit",
            "--parallel",
            "--no-context-shift",
            "--offline",
            "--no-agent",
            "--no-webui",
            "--no-slots",
            "--lazy-mode",
        ]
        .iter()
        .all(|f| has(f))
    {
        return Value::Null;
    }
    let spec = help
        .lines()
        .find(|l| l.trim_start().starts_with("--spec-type "))
        .unwrap_or("");
    let cache_type = |flag: &str| {
        help.split_once(flag)
            .is_some_and(|(_, s)| s.lines().take(4).any(|l| l.contains("q8_0")))
    };
    json!({"mtp":spec.contains("draft-mtp") && has("--spec-draft-n-max"),
        "ngram":spec.contains("ngram-simple"),"expert_cache":has("--moe-cache-mib"),
        "batch":has("--batch-size") && has("--ubatch-size"),"batch_threads":has("--threads-batch"),
        "affinity":has("--cpu-mask") && has("--cpu-strict"),"numa":has("--numa"),
        "kv_q8":cache_type("--cache-type-k TYPE") && cache_type("--cache-type-v TYPE"),
        "load_mode":has("--load-mode"),"op_offload":has("--no-op-offload")})
}
/// One allowed logical CPU per physical core, without escaping the caller's cpuset.
pub fn physical_mask(threads: u32) -> Option<String> {
    let mut set = unsafe { std::mem::zeroed::<libc::cpu_set_t>() };
    if unsafe { libc::sched_getaffinity(0, std::mem::size_of_val(&set), &mut set) } != 0 {
        return None;
    }
    let allowed: Vec<_> = (0..libc::CPU_SETSIZE as usize)
        .filter(|i| unsafe { libc::CPU_ISSET(*i, &set) })
        .collect();
    let mut seen = std::collections::BTreeSet::new();
    let mut digits = vec![0u8; allowed.last()? / 4 + 1];
    for &cpu in &allowed {
        let siblings = std::fs::read_to_string(format!(
            "/sys/devices/system/cpu/cpu{cpu}/topology/thread_siblings_list"
        ))
        .ok()?;
        if seen.len() >= threads as usize {
            break;
        }
        if seen.insert(siblings) {
            digits[cpu / 4] |= 1 << (cpu % 4);
        }
    }
    if seen.len() != threads as usize || seen.len() >= allowed.len() {
        return None;
    }
    Some(format!(
        "0x{}",
        digits
            .iter()
            .rev()
            .map(|n| char::from_digit(*n as u32, 16).unwrap())
            .collect::<String>()
            .trim_start_matches('0')
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn speculative_options_require_the_server_and_exact_flags() {
        let flags="--fit --parallel --no-context-shift --offline --no-agent --no-webui --no-slots --lazy-mode";
        assert!(server_options("older", "current", flags).is_null());
        let help=format!("{flags} --no-moe-cache-mib\n--spec-type none,draft-mtp,ngram-simple\n--spec-draft-n-max N");
        let result = server_options("current", "current", &help);
        assert_eq!(result["mtp"], true);
        assert_eq!(result["expert_cache"], false);
        assert_eq!(server_options("current", "current", flags)["mtp"], false);
    }
}
