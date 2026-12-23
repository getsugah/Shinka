mod advanced;
mod benchmark;
mod catalog;
mod engine;
mod hardware;
mod memory;
mod model;
mod monitor;
mod optimizer;
mod placement;
mod profile;
mod recall;
mod resident;
mod server;
mod storage;
mod trial_server;
mod tuning;
use clap::{Parser, Subcommand};
use serde_json::{json, Value};
use std::path::PathBuf;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn default_engine() -> PathBuf {
    let installed = PathBuf::from("/usr/lib/shinka/engine/llama-completion");
    if std::env::current_exe().is_ok_and(|p| p == std::path::Path::new("/usr/bin/shinka"))
        && installed.is_file()
    {
        installed
    } else {
        "llama-completion".into()
    }
}
#[derive(Parser)]
#[command(version, about = "Shinka — 進化 | diagnostic local, sortie JSON")]
struct Cli {
    #[arg(long, global = true, default_value_os_t=default_engine())]
    engine: PathBuf,
    #[command(subcommand)]
    action: Action,
}

#[derive(Subcommand)]
enum Action {
    /// Mémoire personnelle locale. Une requête JSON sur l'entrée standard.
    Memory,
    Hardware,
    Models {
        #[command(subcommand)]
        action: Models,
    },
    Status,
    Serve(Box<server::Options>),
    /// Modèle résident Shikō, sur socket Unix privé
    Resident(resident::Options),
    Run {
        #[arg(long)]
        profile: Option<i64>,
        #[arg(long)]
        prompt: String,
        #[arg(long, default_value_t = 64)]
        tokens: u32,
    },
    Benchmark(benchmark::Options),
    Optimize(optimizer::Options),
    Profiles {
        #[command(subcommand)]
        action: Profile,
    },

    History {
        id: Option<i64>,
    },
    Engine,
    Inspect {
        model: PathBuf,
    },
    Generate {
        #[arg(long)]
        model: PathBuf,
        #[arg(long, default_value = "cpu")]
        device: String,
        #[arg(long)]
        prompt: String,
        #[arg(long,default_value_t=512,value_parser=clap::value_parser!(u32).range(64..=131072))]
        context: u32,
        #[arg(long,default_value_t=32,value_parser=clap::value_parser!(u32).range(2..=4096))]
        tokens: u32,
        #[arg(long,default_value_t=120,value_parser=clap::value_parser!(u64).range(1..=3600))]
        timeout: u64,
    },
}
#[derive(Subcommand)]
enum Models {
    List,
    Import {
        model: PathBuf,
    },
    /// Modèles proposés, avec une estimation pour cette machine
    Catalog,
    Download {
        id: String,
        /// Émettre l’avancement en JSON sur stderr
        #[arg(long)]
        progress: bool,
    },
    /// Télécharger et installer un fichier GGUF depuis un lien direct HTTP(S)
    DownloadUrl {
        url: String,
        /// Émettre l’avancement en JSON sur stderr
        #[arg(long)]
        progress: bool,
    },
    /// Retirer de la liste, avec les fichiers si Shinka les a téléchargés
    Remove {
        id: i64,
    },
}
#[derive(Subcommand)]
enum Profile {
    Activate { id: i64 },
    List,
    Show { id: i64 },
}
fn run(cli: Cli) -> Result<Value> {
    let llama = engine::Llama(cli.engine);
    match cli.action {
        Action::Memory => recall::command(),
        Action::Serve(opts) => server::serve(llama, *opts),
        Action::Resident(opts) => resident::run(&llama, opts),
        Action::Run {
            profile,
            prompt,
            tokens,
        } => {
            let _guard = storage::Store::open()?.lock_benchmark()?;
            profile::Loaded::load(&llama, profile)?.generate(&llama, &prompt, tokens)
        }
        Action::Status => Ok(
            json!({"active":storage::Store::open()?.active()?,"version":env!("CARGO_PKG_VERSION")}),
        ),
        Action::Models { action } => match action {
            Models::List => catalog::registered(&llama),
            Models::Catalog => catalog::list(&llama),
            Models::Download { id, progress } => catalog::download(&llama, &id, progress),
            Models::DownloadUrl { url, progress } => catalog::download_url(&url, progress),
            Models::Remove { id } => catalog::remove(id),
            Models::Import { model } => {
                storage::Store::open()?.register(&model::inspect(&model, true)?)
            }
        },
        Action::Optimize(opts) => optimizer::run(&llama, opts),
        Action::Profiles { action } => storage::Store::open()?.profiles(match action {
            Profile::Activate { id } => return profile::Loaded::load(&llama, Some(id))?.activate(),
            Profile::List => None,
            Profile::Show { id } => Some(id),
        }),
        Action::Benchmark(opts) => benchmark::run(&llama, opts),
        Action::History { id } => storage::Store::open()?.history(id),
        Action::Hardware => Ok(hardware::report()),
        Action::Engine => llama.probe(),
        Action::Inspect { model } => model::inspect(&model, true),
        Action::Generate {
            model,
            device,
            prompt,
            context,
            tokens,
            timeout,
        } => {
            if tokens >= context || prompt.trim().is_empty() {
                return Err("prompt vide ou génération trop longue".into());
            }
            let _guard = storage::Store::open()?.lock_benchmark()?;
            let path = model.canonicalize()?;
            let metadata = model::inspect(&path, false)?;
            let path = model::entry(&metadata)?;
            let output = llama.generate(
                engine::Request {
                    path: &path,
                    device: &device,
                    prompt: &prompt,
                    context,
                    tokens,
                    timeout,
                    tuning: None,
                },
                &llama.probe()?,
                None,
            )?;
            Ok(json!({"model":metadata,"generation":output}))
        }
    }
}
fn main() {
    match run(Cli::parse()) {
        Ok(value) => {
            use std::io::Write;
            if let Err(e) = writeln!(std::io::stdout().lock(), "{value:#}") {
                if e.kind() != std::io::ErrorKind::BrokenPipe {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
        }
        Err(e) => {
            eprintln!("{}", json!({"error":e.to_string()}));
            std::process::exit(1)
        }
    }
}
