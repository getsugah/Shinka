//! One private server per placement, reused for consecutive measurements.
use crate::{
    engine::{Llama, Request},
    memory::{self, Limits},
    monitor::Monitor,
    Result,
};
use serde_json::{json, Value};
use std::{
    fs::File,
    io::{Read, Seek, Write},
    os::unix::{
        net::UnixStream,
        process::{CommandExt, ExitStatusExt},
    },
    path::PathBuf,
    process::{Child, Command, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};

struct Job(Child);
impl Drop for Job {
    fn drop(&mut self) {
        if !matches!(self.0.try_wait(), Ok(Some(_))) {
            unsafe {
                libc::kill(-(self.0.id() as i32), libc::SIGKILL);
            }
            let _ = self.0.wait();
        }
    }
}
fn spawn(mut cmd: Command, limits: Limits) -> Result<Job> {
    limits.check()?;
    let parent = std::process::id();
    for (key, _) in std::env::vars_os() {
        if key.as_encoded_bytes().starts_with(b"LLAMA_ARG_") {
            cmd.env_remove(key);
        }
    }
    unsafe {
        cmd.pre_exec(move || {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) != 0
                || libc::getppid() as u32 != parent
            {
                return Err(std::io::Error::other("processus parent indisponible"));
            }
            if let Some(mib) = limits.max_as_mib {
                let mut r = libc::rlimit {
                    rlim_cur: 0,
                    rlim_max: 0,
                };
                if libc::getrlimit(libc::RLIMIT_AS, &mut r) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
                r.rlim_cur = r.rlim_cur.min(mib << 20);
                if libc::setrlimit(libc::RLIMIT_AS, &r) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
            }
            Ok(())
        });
    }
    Ok(Job(cmd
        .env("LC_ALL", "C.UTF-8")
        .process_group(0)
        .spawn()?))
}
pub struct Trial {
    job: Job,
    _dir: tempfile::TempDir,
    socket: PathBuf,
    log: File,
    started: Instant,
    load_ms: Option<u128>,
    oom: Option<u64>,
}
impl Trial {
    pub fn spawn(llama: &Llama, r: &Request<'_>, limits: Limits) -> Result<Self> {
        Self::spawn_mode(llama, r, limits, false)
    }
    pub(crate) fn spawn_resident(llama: &Llama, r: &Request<'_>, limits: Limits) -> Result<Self> {
        Self::spawn_mode(llama, r, limits, true)
    }
    fn spawn_mode(llama: &Llama, r: &Request<'_>, limits: Limits, resident: bool) -> Result<Self> {
        let c = r.tuning.ok_or("placement de mesure absent")?.0;
        let dir = tempfile::Builder::new()
            .prefix(if resident { "shiko-" } else { "shinka-trial-" })
            .tempdir_in("/tmp")?;
        let socket = dir.path().join("model.sock");
        let log = tempfile::tempfile()?;
        let mut cmd = Command::new(llama.0.with_file_name("llama-server"));
        cmd.arg("-m")
            .arg(r.path)
            .arg("--host")
            .arg(&socket)
            .args([
                "--offline",
                "--no-webui",
                "--no-agent",
                "--no-slots",
                "--parallel",
                "1",
                "--reasoning",
                "on",
                "--no-context-shift",
                "--lazy-mode",
                "off",
                "--cache-ram",
                "0",
            ])
            .args(c.advanced.args())
            .args([
                "--device",
                if c.device == "cpu" { "none" } else { &c.device },
            ])
            .arg("-c")
            .arg(r.context.to_string())
            .arg("--gpu-layers")
            .arg(c.layers.to_string())
            .arg("--threads")
            .arg(c.threads.to_string());
        if resident {
            // Vulkan enumeration can open a DRM client even with --device none.
            cmd.env("GGML_VK_VISIBLE_DEVICES", "")
                .env("VK_LOADER_DRIVERS_DISABLE", "*")
                .env_remove("VK_LOADER_DRIVERS_SELECT")
                .env("CUDA_VISIBLE_DEVICES", "-1")
                .env("ROCR_VISIBLE_DEVICES", "")
                .env("HIP_VISIBLE_DEVICES", "")
                .args(["--alias", "shinka", "--sleep-idle-seconds", "-1"]);
        } else {
            cmd.arg("--verbose");
        }
        if c.cpu_experts > 0 {
            cmd.arg("--n-cpu-moe").arg(c.cpu_experts.to_string());
        }
        if c.cache == crate::placement::Cache::Host {
            cmd.arg("--no-kv-offload");
        }
        if !c.flash {
            cmd.args(["--flash-attn", "off"]);
        }
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(log.try_clone()?);
        Ok(Self {
            job: spawn(cmd, limits)?,
            _dir: dir,
            socket,
            log,
            started: Instant::now(),
            load_ms: None,
            oom: memory::oom_kills(),
        })
    }
    fn log(&self) -> String {
        self.read_log(false)
    }
    /// Start of the log: the offload counters come before MTP and flash attention messages.
    fn head(&self) -> String {
        self.read_log(true)
    }
    fn read_log(&self, start: bool) -> String {
        // Opening through proc creates an independent offset from the writer.
        use std::os::fd::AsRawFd;
        let Ok(mut f) = File::open(format!("/proc/self/fd/{}", self.log.as_raw_fd())) else {
            return String::new();
        };
        let size = f.metadata().map_or(0, |m| m.len());
        let span = if start { 8 << 20 } else { 256 * 1024 };
        let from = if start { 0 } else { size.saturating_sub(span) };
        let _ = f.seek(std::io::SeekFrom::Start(from));
        let mut bytes = Vec::new();
        let _ = f.take(span).read_to_end(&mut bytes);
        String::from_utf8_lossy(&bytes).into_owned()
    }
    fn check(&mut self, m: &mut Monitor, start: Instant, seconds: u64) -> Result<()> {
        if m.poll(self.job.0.id(), start.elapsed(), 0) {
            return Err("annulation".into());
        }
        m.limits.check()?;
        if let Some(status) = self.job.0.try_wait()? {
            let log = self.log();
            return Err(format!(
                "llama-server {status}: {}",
                memory::diagnostic(
                    &log,
                    status.signal() == Some(libc::SIGKILL),
                    self.oom,
                    memory::oom_kills()
                )
                .or_else(|| log
                    .lines()
                    .rev()
                    .find(|l| l.contains("error") || l.contains("failed")))
                .unwrap_or("arrêt du moteur")
            )
            .into());
        }
        if start.elapsed() >= Duration::from_secs(seconds) || self.log.metadata()?.len() > 64 << 20
        {
            return Err("délai ou volume dépassé".into());
        }
        Ok(())
    }
    fn ready(&mut self, m: &mut Monitor, start: Instant, seconds: u64) -> Result<()> {
        while self.load_ms.is_none() {
            self.check(m, start, seconds)?;
            if let Ok(mut sock) = UnixStream::connect(&self.socket) {
                sock.set_read_timeout(Some(Duration::from_millis(100)))?;
                let mut reply = [0; 512];
                if sock
                    .write_all(
                        b"GET /health HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
                    )
                    .is_ok()
                    && sock
                        .read(&mut reply)
                        .is_ok_and(|n| reply[..n].starts_with(b"HTTP/1.1 200"))
                {
                    self.load_ms = Some(self.started.elapsed().as_millis());
                    break;
                }
            }
            sleep(Duration::from_millis(25));
        }
        Ok(())
    }
    pub(crate) fn stay_resident(
        &mut self,
        monitor: &mut Monitor,
        cancelled: &std::sync::atomic::AtomicBool,
        estimate: u64,
    ) -> Result<Value> {
        use std::sync::atomic::Ordering;
        if let Err(error) = self.ready(monitor, self.started, 120) {
            if cancelled.load(Ordering::Relaxed) {
                return Ok(json!({"stopped":true}));
            }
            return Err(error);
        }
        println!(
            "{}",
            json!({"state":"ready","socket":self.socket,"load_ms":self.load_ms,"estimate_bytes":estimate})
        );
        std::io::stdout().flush()?;
        while !cancelled.load(Ordering::Relaxed) {
            if let Some(status) = self.job.0.try_wait()? {
                let log = self.log();
                let why = memory::diagnostic(
                    &log,
                    status.signal() == Some(libc::SIGKILL),
                    self.oom,
                    memory::oom_kills(),
                );
                return Err(format!(
                    "moteur Shikō arrêté ({status}) : {}",
                    why.or_else(|| log.lines().last())
                        .unwrap_or("cause inconnue")
                )
                .into());
            }
            if self.log.metadata()?.len() > 64 << 20 {
                return Err("journal Shikō trop volumineux".into());
            }
            sleep(Duration::from_millis(100));
        }
        Ok(json!({"stopped":true}))
    }
    pub fn measure(&mut self, r: &Request<'_>, m: &mut Monitor) -> Result<Value> {
        let started = Instant::now();
        let cold = self.load_ms.is_none();
        self.ready(m, started, r.timeout)?;
        let c = r.tuning.ok_or("placement de mesure absent")?.0;
        // Speculative logging can push startup messages out of the rolling excerpt.
        let startup = if cold { self.head() } else { String::new() };
        if cold && c.layers > 0 && !startup.contains(&format!("offloaded {}/", c.layers)) {
            let observed = startup
                .lines()
                .find(|line| line.contains("layers to GPU"))
                .unwrap_or("aucun compteur GPU");
            return Err(format!("placement GPU non confirmé : {observed}").into());
        }
        let mut payload = tempfile::tempfile()?;
        serde_json::to_writer(
            &mut payload,
            &json!({"prompt":r.prompt,"n_predict":r.tokens,"temperature":0,
            "seed":42,"cache_prompt":false,"ignore_eos":r.tuning.is_some_and(|(_,fixed)|fixed),"stream":true}),
        )?;
        payload.rewind()?;
        let output = tempfile::NamedTempFile::new_in(self._dir.path())?;
        let mut file = File::open(output.path())?;
        let mut process = Command::new("curl");
        process
            .args([
                "-q",
                "--silent",
                "--show-error",
                "--fail",
                "--no-buffer",
                "--noproxy",
                "*",
                "--unix-socket",
            ])
            .arg(&self.socket)
            .args([
                "-H",
                "Content-Type: application/json",
                "--data-binary",
                "@-",
                "http://localhost/completion",
            ])
            .stdin(payload)
            .stdout(output.reopen()?)
            .stderr(Stdio::null());
        let mut request = spawn(
            process,
            Limits {
                reserve_ram_mib: 1,
                max_as_mib: None,
                drm_card: None,
                reserve_vram_mib: None,
            },
        )?;
        let sent = Instant::now();
        let mut buf = Vec::new();
        let mut finish = Value::Null;
        let mut text = String::new();
        loop {
            self.check(m, started, r.timeout)?;
            let done = request.0.try_wait()?;
            if output.as_file().metadata()?.len() > 4 << 20 {
                return Err("réponse trop volumineuse".into());
            }
            file.read_to_end(&mut buf)?;
            let mut used = 0;
            for line in buf.split_inclusive(|c| *c == b'\n') {
                if !line.ends_with(b"\n") {
                    break;
                }
                used += line.len();
                let Some(data) = line.strip_prefix(b"data:") else {
                    continue;
                };
                let Ok(v) = serde_json::from_slice::<Value>(data) else {
                    continue;
                };
                if let Some(token) = v["content"].as_str().filter(|s| !s.is_empty()) {
                    m.first_output_ms.get_or_insert(sent.elapsed().as_millis());
                    text.push_str(token);
                }
                if v["stop"] == true {
                    finish = v;
                }
            }
            buf.drain(..used);
            if let Some(status) = done {
                if !status.success() {
                    return Err(format!(
                        "requête de mesure {status} — {}",
                        self.log()
                            .lines()
                            .rev()
                            .find(|l| l.contains("error") || l.contains("failed"))
                            .unwrap_or("voir moteur")
                    )
                    .into());
                }
                break;
            }
            sleep(Duration::from_millis(15));
        }
        let t = &finish["timings"];
        let count = |k: &str| {
            t[k].as_u64()
                .filter(|n| *n > 0)
                .ok_or("compteur de tokens absent")
        };
        let prompt = count("prompt_n")?;
        let tokens = count("predicted_n")?;
        let evaluated = finish["tokens_evaluated"].as_u64().unwrap_or(prompt);
        let time = |k: &str| {
            t[k].as_f64()
                .filter(|n| n.is_finite() && *n > 0.)
                .ok_or("durée de mesure invalide")
        };
        let p = time("prompt_ms")?;
        let g = time("predicted_ms")?;
        if finish["truncated"] == true
            || text.trim_end_matches('�').contains('�')
            || (r.tuning.is_some_and(|(_, fixed)| fixed) && tokens != u64::from(r.tokens))
        {
            return Err("sortie tronquée, corrompue ou de longueur inattendue".into());
        }
        let log = self.log();
        if [
            "VK_ERROR_DEVICE_LOST",
            "VK_ERROR_OUT_OF_DEVICE_MEMORY",
            "HIP error:",
        ]
        .iter()
        .any(|needle| log.contains(needle))
        {
            return Err("erreur GPU signalée".into());
        }
        if cold
            && c.cpu_experts > 0
            && c.advanced.expert_cache.unwrap_or(0) > 0
            && !startup.lines().chain(log.lines()).any(|l| {
                l.split_once("MoE cache size =")
                    .and_then(|(_, v)| v.split_whitespace().next()?.parse::<f64>().ok())
                    .is_some_and(|size| size > 0.)
            })
        {
            return Err("activation du cache d’experts non confirmée".into());
        }
        let drafted = t["draft_n"].as_u64();
        let accepted = t["draft_n_accepted"].as_u64();
        if matches!(c.advanced.draft.as_deref(), Some("mtp" | "ngram")) && drafted.unwrap_or(0) == 0
        {
            return Err("spéculation demandée sans propositions mesurées".into());
        }
        m.timings = vec![
            format!("common_perf_print: prompt eval time = {p} ms / {prompt} tokens"),
            format!("common_perf_print: eval time = {g} ms / {tokens} runs"),
        ];
        Ok(
            json!({"text":text,"context":r.context,"prompt_tokens":evaluated,
            "load_ms":if cold{self.load_ms}else{None},"drafted":drafted,"accepted":accepted,
            "draft_acceptance":drafted.filter(|n|*n>0).zip(accepted).map(|(n,a)|a as f64/n as f64),
            "timings":t,"limits":finish["generation_settings"]}),
        )
    }
}
