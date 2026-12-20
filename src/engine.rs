use super::Result;
use crate::placement::{Cache, Candidate};
use serde_json::{json, Value};
use std::{
    io::{Read, Seek},
    os::unix::process::{CommandExt, ExitStatusExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};

pub struct Request<'a> {
    pub path: &'a Path,
    pub device: &'a str,
    pub prompt: &'a str,
    pub context: u32,
    pub tokens: u32,
    pub timeout: u64,
    pub tuning: Option<(&'a Candidate, bool)>,
}
pub struct Llama(pub PathBuf);
// A fixed-length measurement may legitimately continue with blank lines, or stop in the
// middle of a character: only the number of generated tokens, checked apart, matters there.
fn plausible(out: &str, fixed_length: bool) -> bool {
    let text = out.trim_end();
    if fixed_length {
        !text.trim_end_matches('�').contains('�')
    } else {
        !text.is_empty() && !text.contains('�')
    }
}
impl Llama {
    fn call(
        &self,
        args: &[&str],
        seconds: u64,
        mut monitor: Option<&mut crate::monitor::Monitor>,
    ) -> Result<(String, String)> {
        let mut out = tempfile::tempfile()?;
        let mut log = tempfile::tempfile()?;
        let mut command = Command::new(&self.0);
        let parent = std::process::id();
        let limits = monitor.as_ref().map(|m| m.limits);
        if let Some(l) = limits {
            l.check()?;
        }
        let before = crate::memory::oom_kills();
        // Linux: stop the engine even if Shinka is killed during inference.
        unsafe {
            command.pre_exec(move || {
                if let Some(mib) = limits.and_then(|l| l.max_as_mib) {
                    let mut current = libc::rlimit {
                        rlim_cur: 0,
                        rlim_max: 0,
                    };
                    if libc::getrlimit(libc::RLIMIT_AS, &mut current) != 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                    let bytes = (mib << 20).min(current.rlim_cur);
                    let limit = libc::rlimit {
                        rlim_cur: bytes,
                        rlim_max: bytes,
                    };
                    if libc::setrlimit(libc::RLIMIT_AS, &limit) != 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                }
                if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
                if libc::getppid() as u32 != parent {
                    return Err(std::io::Error::from_raw_os_error(libc::ESRCH));
                }
                Ok(())
            });
        }
        for (key, _) in std::env::vars_os() {
            if key.as_encoded_bytes().starts_with(b"LLAMA_ARG_") {
                command.env_remove(key);
            }
        }
        // Measurements are parsed from the log: a French locale would print decimal commas.
        let mut child = command
            .env("LC_ALL", "C.UTF-8")
            .args(args)
            .stdin(Stdio::null())
            .stdout(out.try_clone()?)
            .stderr(log.try_clone()?)
            .process_group(0)
            .spawn()
            .map_err(|e| format!("{}: {e}", self.0.display()))?;
        let start = Instant::now();
        let status = loop {
            let elapsed = start.elapsed();
            let output = out.metadata().map(|m| m.len()).unwrap_or(u64::MAX);
            let cancelled = monitor
                .as_deref_mut()
                .is_some_and(|m| m.poll(child.id(), elapsed, output));
            let shortage = limits.and_then(|l| l.check().err());
            if cancelled
                || shortage.is_some()
                || elapsed > Duration::from_secs(seconds)
                || log.metadata().map(|m| m.len()).unwrap_or(u64::MAX) > 64 << 20
                || output > 1 << 20
            {
                unsafe {
                    libc::kill(-(child.id() as i32), libc::SIGKILL);
                }
                child.wait()?;
                if let Some(e) = shortage {
                    return Err(e);
                }
                return Err(if cancelled {
                    "annulation"
                } else {
                    "délai ou volume de sortie dépassé"
                }
                .into());
            }
            if let Some(s) = child.try_wait()? {
                break s;
            }
            sleep(Duration::from_millis(25))
        };
        out.rewind()?;
        log.rewind()?;
        let mut stdout = String::new();
        let mut stderr = String::new();
        log.take(64 << 20).read_to_string(&mut stderr)?;
        if let Some(m) = monitor {
            m.timings = stderr
                .lines()
                .filter(|l| l.contains("common_perf_print:"))
                .take(32)
                .map(|s| s.chars().take(512).collect())
                .collect();
        }
        if !status.success() {
            let cause = crate::memory::diagnostic(
                &stderr,
                status.signal() == Some(libc::SIGKILL),
                before,
                crate::memory::oom_kills(),
            );
            return Err(format!(
                "llama.cpp {status} — {}",
                cause
                    .or_else(|| stderr.lines().last())
                    .unwrap_or("cause inconnue")
                    .chars()
                    .take(512)
                    .collect::<String>()
            )
            .into());
        }
        out.take(1 << 20).read_to_string(&mut stdout)?;
        Ok((stdout, stderr))
    }
    fn info(&self, arg: &str) -> Result<String> {
        let (o, e) = self.call(&[arg], 10, None)?;
        Ok(format!("{o}\n{e}").trim().to_owned())
    }
    pub fn devices(&self) -> Result<Vec<Value>> {
        let devices = self.info("--list-devices")?;
        let detected: Vec<_> = devices
            .lines()
            .filter_map(|line| {
                let (id, name) = line.trim().split_once(": ")?;
                (id.ends_with(|c: char| c.is_ascii_digit())
                    && id.chars().all(|c| c.is_ascii_alphanumeric()))
                .then(|| json!({"id":id,"description":name}))
            })
            .collect();
        Ok(detected)
    }
    pub fn probe(&self) -> Result<Value> {
        let version = self.info("--version")?;
        let help = self.info("--help")?;
        let required = [
            "--device",
            "--gpu-layers",
            "--no-display-prompt",
            "--no-conversation",
            "--simple-io",
            "--verbose",
            "--list-devices",
        ];
        for flag in required {
            if !help.contains(flag) {
                return Err(format!("option manquante : {flag}").into());
            }
        }
        let detected = self.devices()?;
        let tuning = ["--threads ", "--no-context-shift", "--ignore-eos", "--temp"]
            .iter()
            .all(|flag| help.contains(flag));
        let q8_key = help
            .split_once("--cache-type-k TYPE")
            .is_some_and(|(_, s)| s.lines().take(3).any(|l| l.contains("q8_0")));
        Ok(json!({
            "version":version,"detected_devices":detected,"required_flags":required,
            "generation_tested":false,"tuning":tuning,"q8_key":q8_key,
            "expert_prefix":help.contains("--n-cpu-moe"),"kv_host":help.contains("--no-kv-offload"),
            "kv_types":help.contains("--cache-type-k") && help.contains("--cache-type-v"),
            "reasoning":help.contains("--reasoning "),"lazy":help.contains("--lazy-mode")
        }))
    }
    pub fn count_tokens(
        &self,
        path: &Path,
        prompt: &str,
        timeout: u64,
        monitor: &mut crate::monitor::Monitor,
    ) -> Result<u32> {
        let tokenizer = Llama(self.0.with_file_name("llama-tokenize"));
        let (out, _) = tokenizer.call(
            &[
                "-m",
                path.to_str().ok_or("chemin non UTF-8")?,
                "-p",
                prompt,
                "--ids",
            ],
            timeout,
            Some(monitor),
        )?;
        let ids: Vec<i64> = serde_json::from_str(&out)?;
        Ok(ids.len().try_into()?)
    }
    pub fn generate(
        &self,
        request: Request<'_>,
        probe: &Value,
        monitor: Option<&mut crate::monitor::Monitor>,
    ) -> Result<Value> {
        let Request {
            path,
            device,
            prompt,
            context,
            tokens,
            timeout,
            tuning,
        } = request;
        let cpu = device == "cpu";
        if !cpu
            && !probe["detected_devices"]
                .as_array()
                .unwrap()
                .iter()
                .any(|d| d["id"] == device)
        {
            return Err("périphérique absent de shinka engine".into());
        }
        let ctx = context.to_string();
        let count = tokens.to_string();
        let (threads, layers) = tuning
            .map(|(c, _)| (c.threads, c.layers))
            .unwrap_or((0, if cpu { 0 } else { 99 }));
        let thread_count = threads.to_string();
        let placement = layers.to_string();
        let mut args = vec![
            "-m",
            path.to_str().ok_or("chemin non UTF-8")?,
            "--device",
            if cpu { "none" } else { device },
            "--gpu-layers",
            &placement,
            "-c",
            &ctx,
            "-n",
            &count,
            "-p",
            prompt,
            "--seed",
            "42",
            "--no-display-prompt",
            "--no-conversation",
            "--simple-io",
            "--verbose",
        ];
        let prefix;
        if let Some((c, fixed_length)) = tuning {
            args.extend([
                "--threads",
                &thread_count,
                "--no-context-shift",
                "--temp",
                "0",
            ]);
            if fixed_length {
                args.push("--ignore-eos")
            }
            if probe["reasoning"] == true {
                args.extend(["--reasoning", "on"])
            }
            if probe["lazy"] == true {
                args.extend(["--lazy-mode", "on"])
            }
            if c.cpu_experts > 0 {
                prefix = c.cpu_experts.to_string();
                args.extend(["--n-cpu-moe", &prefix]);
            }
            if probe["kv_types"] == true {
                args.extend([
                    "--cache-type-k",
                    if c.cache == Cache::Q8Key {
                        "q8_0"
                    } else {
                        "f16"
                    },
                    "--cache-type-v",
                    "f16",
                ]);
            }
            if c.cache == Cache::Host {
                args.push("--no-kv-offload")
            }
            if !c.flash {
                args.extend(["--flash-attn", "off"])
            }
        }
        let (out, log) = self.call(&args, timeout, monitor)?;
        if let Some((c, _)) = tuning {
            if c.cache == Cache::Q8Key && !log.contains("K (q8_0)") {
                return Err("cache K q8_0 non confirmé".into());
            }
            if c.cache == Cache::Host
                && (!log.contains("CPU KV buffer size")
                    || log.contains(&format!("{device} KV buffer size")))
            {
                return Err("cache CPU non confirmé".into());
            }
            if !cpu && !log.contains(&format!("offloaded {layers}/")) {
                return Err("nombre de couches GPU demandé non confirmé".into());
            }
            if [
                "VK_ERROR_DEVICE_LOST",
                "VK_ERROR_OUT_OF_DEVICE_MEMORY",
                "HIP error:",
            ]
            .iter()
            .any(|msg| log.contains(msg))
            {
                return Err("erreur GPU signalée par le moteur".into());
            }
        }
        if !plausible(&out, tuning.is_some_and(|(_, fixed)| fixed))
            || !log.lines().any(|l| {
                l.contains("eval time")
                    && l.contains("runs")
                    && !l.contains("prompt")
                    && l.split_once('/')
                        .and_then(|(_, s)| s.split_whitespace().next()?.parse::<u32>().ok())
                        .is_some_and(|n| n > 0)
            })
        {
            return Err("génération non confirmée".into());
        }
        if !cpu
            && !(log.contains(&format!("{device} model buffer size"))
                && log.lines().any(|l| {
                    l.contains("offloaded ")
                        && !l.contains("offloaded 0/")
                        && l.contains("layers to GPU")
                }))
        {
            return Err("transfert GPU non confirmé".into());
        }
        Ok(
            json!({"device":device,"version":probe["version"],"text":out.trim_end(),"context":context,"requested_tokens":tokens}),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn blank_continuation_is_a_valid_measurement() {
        assert!(plausible("\n \n \n\n", true) && plausible("Once �\n\n", true));
        assert!(!plausible("a�b�c", true));
        assert!(!plausible("\n \n", false) && !plausible("Once �", false));
    }
}
