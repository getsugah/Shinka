// Curated downloads and a size-based estimate of what this machine can run.
use crate::{engine::Llama, hardware, model, storage::Store, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs,
    os::unix::{ffi::OsStrExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread::sleep,
    time::Duration,
};

const GIB: u64 = 1 << 30;

#[derive(Deserialize)]
struct Entry {
    id: String,
    name: String,
    publisher: String,
    summary: String,
    license: String,
    moe: bool,
    repo: String,
    revision: String,
    variants: Vec<Variant>,
}
#[derive(Deserialize)]
struct Variant {
    name: String,
    bytes: u64,
    files: Vec<Remote>,
}
#[derive(Deserialize)]
struct Remote {
    path: String,
    bytes: u64,
    sha256: String,
}
fn entries() -> Result<Vec<Entry>> {
    Ok(serde_json::from_str(include_str!(
        "../catalogue/catalogue.json"
    ))?)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Fit {
    Ideal,
    Slow,
    Large,
}
/// Memory of the host, in bytes. Totals, so the verdict does not change with running applications.
pub struct Host {
    pub vram: u64,
    pub ram: u64,
}
impl Host {
    pub fn detect(engine: &Llama) -> Self {
        // Memory as seen by the engine: a card without a working driver does not count.
        let vram = engine
            .devices()
            .unwrap_or_default()
            .iter()
            .filter_map(|d| {
                let text = d["description"].as_str()?;
                text.split_once(" MiB,")?
                    .0
                    .rsplit('(')
                    .next()?
                    .parse::<u64>()
                    .ok()
            })
            .max()
            .unwrap_or(0)
            << 20;
        let ram = hardware::report()["ram_kib"].as_u64().unwrap_or(0) << 10;
        Self { vram, ram }
    }
    /// Same margins as the optimizer (1 GiB, then 10 %) on the card. On the host, 4 GiB for the desktop,
    /// or half of the memory on small machines.
    pub fn fit(&self, bytes: u64) -> Fit {
        let card = self.vram.saturating_sub(GIB) / 10 * 9;
        let host = (self.ram - (4 * GIB).min(self.ram / 2)) / 10 * 8;
        if bytes <= card {
            Fit::Ideal
        } else if bytes <= card + host {
            Fit::Slow
        } else {
            Fit::Large
        }
    }
}
impl Entry {
    // Largest version that fits on the card, else the smallest one.
    fn choose(&self, host: &Host) -> (&Variant, Fit) {
        let v = self
            .variants
            .iter()
            .find(|v| host.fit(v.bytes) == Fit::Ideal)
            .unwrap_or_else(|| self.variants.last().expect("catalogue vide"));
        (v, host.fit(v.bytes))
    }
}
impl Variant {
    fn dir(&self) -> Result<PathBuf> {
        Ok(Store::dir()?.join("models").join(&self.name))
    }
    fn target(&self, dir: &Path, f: &Remote) -> Result<PathBuf> {
        Ok(dir.join(
            Path::new(&f.path)
                .file_name()
                .ok_or("nom de fichier invalide")?,
        ))
    }
    fn received(&self, dir: &Path) -> Result<u64> {
        let mut n = 0;
        for f in &self.files {
            let path = self.target(dir, f)?;
            n += size(&path).max(size(&partial(&path)));
        }
        Ok(n)
    }
}
fn partial(path: &Path) -> PathBuf {
    path.with_extension("gguf.part")
}
fn size(path: &Path) -> u64 {
    fs::metadata(path).map_or(0, |m| m.len())
}
fn free_space(dir: &Path) -> Result<u64> {
    let mut dir = dir;
    while !dir.exists() {
        dir = dir.parent().ok_or("dossier introuvable")?;
    }
    let path = std::ffi::CString::new(dir.as_os_str().as_bytes())?;
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(path.as_ptr(), &mut s) } != 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(s.f_bavail * s.f_frsize)
}

pub fn list(engine: &Llama) -> Result<Value> {
    let host = Host::detect(engine);
    let known = Store::open()?.models()?;
    let space = free_space(&Store::dir()?)?;
    let mut recommended = false;
    let mut rows = vec![];
    for e in entries()? {
        let (v, fit) = e.choose(&host);
        let dir = v.dir()?;
        let first = v.target(&dir, &v.files[0])?;
        let installed = first.is_file()
            && known
                .as_array()
                .is_some_and(|k| k.iter().any(|m| m["path"] == json!(first)));
        let received = if installed { 0 } else { v.received(&dir)? };
        // The catalogue is in order of preference: the first ideal model is the suggestion.
        let suggested = fit == Fit::Ideal && !recommended;
        recommended |= suggested;
        rows.push((fit, json!({
            "id":e.id,"name":e.name,"publisher":e.publisher,"summary":e.summary,"moe":e.moe,"license":e.license,
            "variant":v.name,"bytes":v.bytes,"fit":fit,"recommended":suggested,"installed":installed,
            "received":received,"space":installed || v.bytes.saturating_sub(received) + GIB <= space
        })));
    }
    // Usable models first, each group in order of preference.
    rows.sort_by_key(|r| r.0);
    let rows: Vec<_> = rows.into_iter().map(|r| r.1).collect();
    Ok(json!({"vram":host.vram,"ram":host.ram,"free_disk":space,"models":rows}))
}

/// Adds size and verdict to the registered models.
pub fn registered(engine: &Llama) -> Result<Value> {
    let host = Host::detect(engine);
    let root = Store::dir()?.join("models");
    let mut rows = Store::open()?.models()?;
    for row in rows.as_array_mut().into_iter().flatten() {
        let path = PathBuf::from(row["path"].as_str().unwrap_or_default());
        row["available"] = json!(path.is_file());
        row["downloaded"] = json!(path.starts_with(&root));
        row["fit"] = json!(host.fit(row["bytes"].as_u64().unwrap_or(0)));
        // Read from the file: entries registered by older versions lack these facts.
        let info = crate::model::inspect(&path, false).unwrap_or_default();
        let fields = &info["metadata"];
        let arch = fields["general.architecture"].as_str().unwrap_or_default();
        row["quantization"] = json!(crate::model::quantization(
            &path,
            fields["general.file_type"].as_u64()
        ));
        row["mtp"] = json!(info["mtp"] == true);
        row["layers"] = fields[format!("{arch}.block_count")].clone();
        row["experts"] = fields[format!("{arch}.expert_count")].clone();
        row["experts_used"] = fields[format!("{arch}.expert_used_count")].clone();
    }
    Ok(rows)
}

/// Forgets a model. Only files downloaded by Shinka are deleted.
pub fn remove(id: i64) -> Result<Value> {
    let db = Store::open()?;
    let _guard = db.lock_benchmark()?;
    let path = PathBuf::from(db.model_path(id)?);
    let root = Store::dir()?.join("models");
    let deleted = path.parent().and_then(Path::parent) == Some(&root);
    if deleted {
        let dir = path.parent().ok_or("chemin invalide")?;
        if dir.exists() {
            fs::remove_dir_all(dir)?;
        }
    }
    db.unregister(id)?;
    Ok(json!({"removed":id,"files_deleted":deleted}))
}

fn report(progress: bool, stage: &str, done: u64, total: u64) {
    if progress {
        eprintln!("{}", json!({"stage":stage,"received":done,"bytes":total}));
    }
}
fn fetch(
    url: &str,
    part: &Path,
    stop: &AtomicBool,
    direct_limit: Option<u64>,
    mut tick: impl FnMut(),
) -> Result<()> {
    let mut cmd = Command::new("curl");
    // -q: ignore the personal curl configuration.
    let protocols = if direct_limit.is_some() {
        "=http,https"
    } else {
        "=https"
    };
    cmd.args([
        "-q",
        "--fail",
        "--silent",
        "--show-error",
        "--location",
        "--proto",
        protocols,
        "--proto-redir",
        protocols,
        "--connect-timeout",
        "20",
        "--speed-limit",
        "1024",
        "--speed-time",
        "60",
        "--retry",
        "5",
    ]);
    if let Some(limit) = direct_limit {
        cmd.args(["--globoff", "--disallow-username-in-url", "--max-filesize"])
            .arg(limit.to_string());
    } else {
        cmd.args(["--continue-at", "-"]);
    }
    cmd.arg("--output")
        .arg(part)
        .args(["--", url])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .process_group(0);
    unsafe {
        cmd.pre_exec(|| {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let mut child = cmd.spawn().map_err(|e| format!("curl : {e}"))?;
    while child.try_wait()?.is_none() {
        if stop.load(Ordering::Relaxed) {
            child.kill()?;
            child.wait()?;
            return Err("annulation".into());
        }
        tick();
        sleep(Duration::from_millis(250));
    }
    let out = child.wait_with_output()?;
    if !out.status.success() {
        if direct_limit.is_some() {
            return Err(match out.status.code() {
                Some(22) => "le serveur a refusé le téléchargement (erreur HTTP)".into(),
                Some(63) => "espace disque insuffisant pour le fichier".into(),
                Some(code) => format!("téléchargement interrompu (curl {code})").into(),
                None => "téléchargement interrompu".into(),
            });
        }
        return Err(format!(
            "téléchargement interrompu : {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )
        .into());
    }
    Ok(())
}

fn cancellation() -> Result<Arc<AtomicBool>> {
    let stop = Arc::new(AtomicBool::new(false));
    for signal in [libc::SIGINT, libc::SIGTERM] {
        signal_hook::flag::register(signal, stop.clone())?;
    }
    Ok(stop)
}

pub fn download_url(url: &str, progress: bool) -> Result<Value> {
    let address = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .ok_or("un lien HTTP ou HTTPS est requis")?;
    let address = address.split(['?', '#']).next().unwrap_or_default();
    let (host, path) = address.split_once('/').unwrap_or((address, ""));
    if host.is_empty()
        || host.contains('@')
        || url.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err("lien HTTP ou HTTPS invalide".into());
    }
    let name = path.rsplit('/').next().unwrap_or_default();
    let mut name: String = name
        .chars()
        .take(180)
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    name = name.trim_start_matches('.').to_owned();
    if name.is_empty() {
        name = "modele.gguf".into();
    } else if !name.to_ascii_lowercase().ends_with(".gguf") {
        name.push_str(".gguf");
    }

    let db = Store::open()?;
    let root = Store::dir()?.join("models");
    fs::create_dir_all(&root)?;
    let limit = free_space(&root)?.saturating_sub(GIB);
    if limit == 0 {
        return Err("espace disque insuffisant".into());
    }
    let dir = tempfile::Builder::new().prefix("lien-").tempdir_in(root)?;
    let path = dir.path().join(name);
    let part = partial(&path);
    let stop = cancellation()?;
    fetch(url, &part, &stop, Some(limit), || {
        report(progress, "download", size(&part), 0);
    })?;
    let bytes = size(&part);
    report(progress, "download", bytes, 0);
    report(progress, "verify", bytes, bytes);
    fs::rename(&part, &path)?;
    let info = model::inspect(&path, true)
        .map_err(|e| format!("un fichier GGUF complet est requis : {e}"))?;
    if stop.load(Ordering::Relaxed) {
        return Err("annulation".into());
    }
    let registered = db.register(&info)?;
    let _installed = dir.keep();
    Ok(registered)
}

pub fn download(engine: &Llama, id: &str, progress: bool) -> Result<Value> {
    let list = entries()?;
    let entry = list
        .iter()
        .find(|e| e.id == id)
        .ok_or("modèle absent du catalogue")?;
    let (v, fit) = entry.choose(&Host::detect(engine));
    if fit == Fit::Large {
        return Err("modèle trop gros pour la mémoire de cette machine".into());
    }
    let base = format!(
        "https://huggingface.co/{}/resolve/{}",
        entry.repo, entry.revision
    );
    install(v, &base, progress)
}
fn install(v: &Variant, base: &str, progress: bool) -> Result<Value> {
    let dir = v.dir()?;
    if v.bytes.saturating_sub(v.received(&dir)?) + GIB > free_space(&dir)? {
        return Err("espace disque insuffisant".into());
    }
    fs::create_dir_all(&dir)?;
    let lock = fs::File::create(dir.join(".lock"))?;
    lock.try_lock()
        .map_err(|_| "téléchargement déjà en cours")?;
    let stop = cancellation()?;
    for f in &v.files {
        let path = v.target(&dir, f)?;
        if size(&path) == f.bytes {
            continue;
        }
        let part = partial(&path);
        if size(&part) > f.bytes {
            fs::remove_file(&part)?;
        }
        if size(&part) < f.bytes {
            fetch(&format!("{base}/{}", f.path), &part, &stop, None, || {
                report(progress, "download", v.received(&dir).unwrap_or(0), v.bytes)
            })?;
        }
        fs::rename(&part, &path)?;
    }
    report(progress, "verify", v.bytes, v.bytes);
    let first = v.target(&dir, &v.files[0])?;
    let checked = model::inspect(&first, true).and_then(|info| {
        let same = info["shards"].as_array().is_some_and(|s| {
            s.len() == v.files.len()
                && s.iter()
                    .zip(&v.files)
                    .all(|(a, b)| a["sha256"] == json!(b.sha256))
        });
        if same {
            Ok(info)
        } else {
            Err("empreinte différente de celle du catalogue".into())
        }
    });
    let info = match checked {
        Ok(info) => info,
        Err(e) => {
            for f in &v.files {
                let _ = fs::remove_file(v.target(&dir, f)?);
            }
            return Err(format!("fichier téléchargé refusé : {e}").into());
        }
    };
    Store::open()?.register(&info)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn verdict_depends_on_card_and_memory() {
        let pc = Host {
            vram: 16 * GIB,
            ram: 32 * GIB,
        };
        assert_eq!(pc.fit(13 * GIB), Fit::Ideal);
        assert_eq!(pc.fit(17 * GIB), Fit::Slow);
        assert_eq!(pc.fit(60 * GIB), Fit::Large);
        let laptop = Host {
            vram: 0,
            ram: 8 * GIB,
        };
        assert_eq!(laptop.fit(3 * GIB), Fit::Slow);
        assert_eq!(laptop.fit(5 * GIB), Fit::Large);
        let small = Host {
            vram: 0,
            ram: 4 * GIB,
        };
        assert_eq!(small.fit(GIB), Fit::Slow);
        assert_eq!(small.fit(3 * GIB), Fit::Large);
    }
    #[test]
    fn catalogue_is_consistent() {
        let list = entries().unwrap();
        let mut names = std::collections::HashSet::new();
        for e in &list {
            assert!(names.insert(&e.id));
            assert_eq!(e.revision.len(), 40);
            assert!(e.variants.windows(2).all(|v| v[0].bytes > v[1].bytes));
            for v in &e.variants {
                assert!(names.insert(&v.name) && !v.name.contains('/'));
                assert_eq!(v.bytes, v.files.iter().map(|f| f.bytes).sum::<u64>());
                assert!(v.files.iter().all(|f| f.sha256.len() == 64
                    && f.path.ends_with(".gguf")
                    && !f.path.contains("..")));
            }
        }
    }
    #[test]
    fn picks_the_best_version_for_the_card() {
        let list = entries().unwrap();
        let gemma = list.iter().find(|e| e.id == "gemma-4-26b").unwrap();
        let pick = |vram| {
            gemma
                .choose(&Host {
                    vram: vram * GIB,
                    ram: 32 * GIB,
                })
                .0
                .name
                .clone()
        };
        assert!(pick(24).ends_with("Q4_K_M"));
        assert!(pick(16).ends_with("Q3_K_M"));
        assert!(pick(8).ends_with("IQ3_XXS"));
    }
}
