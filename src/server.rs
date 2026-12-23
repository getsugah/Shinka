// Expose a narrow text-only API. llama-server listens on a private Unix socket.
use crate::{engine::Llama, placement::Cache, profile::Loaded, storage::Store, Result};
use axum::{
    body::Body,
    extract::{DefaultBodyLimit, State},
    http::{header, StatusCode},
    middleware::{self, Next},
    response::Response,
    routing::{get, post},
    Json, Router,
};
use hyper_util::{rt::TokioIo, service::TowerToHyperService};
use serde_json::{json, Value};
use std::{
    fs,
    net::{IpAddr, SocketAddr},
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    process::Stdio,
    sync::Arc,
    time::Duration,
};
use subtle::ConstantTimeEq;
use tokio::{
    net::{TcpListener, UnixStream},
    process::Command,
    signal::unix::{signal, SignalKind},
};
use tokio_rustls::{
    rustls::{
        pki_types::{pem::PemObject, CertificateDer, PrivateKeyDer},
        ServerConfig,
    },
    TlsAcceptor,
};

#[derive(clap::Args)]
pub struct Options {
    #[arg(long, default_value = "127.0.0.1")]
    bind: IpAddr,
    #[arg(long,default_value_t=8787,value_parser=clap::value_parser!(u16).range(1..))]
    port: u16,
    #[arg(long)]
    profile: Option<i64>,
    /// Retenir ce profil pour les prochains démarrages
    #[arg(long)]
    activate: bool,
    /// Contexte plus court que celui du réglage
    #[arg(long,value_parser=clap::value_parser!(u32).range(256..))]
    context: Option<u32>,
    #[command(flatten)]
    tuning: crate::tuning::Tuning,
    #[arg(long)]
    token_file: Option<PathBuf>,
    #[arg(long, requires = "tls_key")]
    tls_cert: Option<PathBuf>,
    #[arg(long, requires = "tls_cert")]
    tls_key: Option<PathBuf>,
}
#[derive(Clone)]
struct Api {
    socket: PathBuf,
    key: Option<Arc<String>>,
    profile: i64,
    context: u32,
    params: Value,
    tuning: Value,
    split: Option<Value>,
    /// gpt-oss has no thinking switch: the lowest effort is the closest.
    effort_only: bool,
}
type Http<T> = std::result::Result<T, StatusCode>;
async fn authorize(
    State(api): State<Api>,
    req: axum::extract::Request,
    next: Next,
) -> Http<Response> {
    if req.headers().contains_key(header::ORIGIN) {
        return Err(StatusCode::FORBIDDEN);
    }
    if let Some(token) = api.key {
        let value = req
            .headers()
            .get(header::AUTHORIZATION)
            .ok_or(StatusCode::UNAUTHORIZED)?;
        if !bool::from(token.as_bytes().ct_eq(value.as_bytes())) {
            return Err(StatusCode::UNAUTHORIZED);
        }
    }
    Ok(next.run(req).await)
}
async fn relay(api: &Api, path: &'static str, data: Option<Value>) -> Http<Response> {
    let sock = UnixStream::connect(&api.socket)
        .await
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let (mut sender, conn) = hyper::client::conn::http1::handshake(TokioIo::new(sock))
        .await
        .map_err(|_| StatusCode::BAD_GATEWAY)?;
    tokio::spawn(async move {
        if let Err(error) = conn.await {
            if !error.is_canceled() {
                eprintln!("Shinka · llama-server {path} · {error}");
            }
        }
    });
    let req = hyper::Request::builder()
        .method(if data.is_some() { "POST" } else { "GET" })
        .uri(path)
        .header("host", "localhost")
        .header("content-type", "application/json")
        .body(Body::from(data.map(|v| v.to_string()).unwrap_or_default()))
        .map_err(|_| StatusCode::BAD_REQUEST)?;
    let mut res = sender
        .send_request(req)
        .await
        .map_err(|_| StatusCode::BAD_GATEWAY)?;
    res.headers_mut()
        .remove(header::ACCESS_CONTROL_ALLOW_ORIGIN);
    res.headers_mut().remove(header::TRANSFER_ENCODING);
    Ok(res.map(Body::new))
}
// Text only. Tool calls are relayed to the client, nothing is ever executed here.
fn message(m: &Value) -> bool {
    let Some(map) = m.as_object() else {
        return false;
    };
    let extra: &[&str] = match m["role"].as_str() {
        Some("user" | "system") => &[],
        Some("assistant") => &["tool_calls", "reasoning_content"],
        Some("tool") if m["tool_call_id"].is_string() => &["tool_call_id"],
        _ => return false,
    };
    m["content"].is_string()
        && map
            .keys()
            .all(|k| k == "role" || k == "content" || extra.contains(&k.as_str()))
        && map.get("reasoning_content").is_none_or(Value::is_string)
        && map.get("tool_calls").is_none_or(|calls| {
            calls.as_array().is_some_and(|calls| {
                !calls.is_empty()
                    && calls.iter().all(|c| {
                        c["type"] == "function"
                            && c["id"].is_string()
                            && c["function"]["name"].is_string()
                            && c["function"]["arguments"].is_string()
                    })
            })
        })
}
fn payload(mut data: Value, chat: bool, context: u32) -> Http<Value> {
    let bad = StatusCode::BAD_REQUEST;
    let map = data.as_object_mut().ok_or(bad)?;
    if map.get("model").is_some_and(|m| m != "shinka") {
        return Err(StatusCode::NOT_FOUND);
    }
    let allowed = [
        "model",
        "temperature",
        "max_tokens",
        "max_completion_tokens",
        "top_p",
        "stop",
        "seed",
        "stream",
        "stream_options",
        "frequency_penalty",
        "presence_penalty",
        if chat { "messages" } else { "prompt" },
        if chat { "tools" } else { "prompt" },
        if chat { "reasoning_effort" } else { "prompt" },
        if chat {
            "thinking_budget_tokens"
        } else {
            "prompt"
        },
        "timings_per_token",
    ];
    if map.keys().any(|k| !allowed.contains(&k.as_str())) {
        return Err(bad);
    }
    // Kept narrow: the template itself cannot be changed by a client.
    if map
        .get("reasoning_effort")
        .is_some_and(|v| !matches!(v.as_str(), Some("none" | "low" | "medium" | "high")))
        || map
            .get("thinking_budget_tokens")
            .is_some_and(|v| !v.is_u64())
        || map
            .get("timings_per_token")
            .is_some_and(|v| !v.is_boolean())
    {
        return Err(bad);
    }
    if map.get("reasoning_effort").is_some_and(|v| v == "none") {
        map.insert(
            "chat_template_kwargs".into(),
            json!({"enable_thinking":false}),
        );
        // Qwen4 refuses an effort level next to this switch.
        map.remove("reasoning_effort");
        map.insert("thinking_budget_tokens".into(), json!(0));
    }
    if chat {
        let msgs = map.get("messages").and_then(Value::as_array).ok_or(bad)?;
        if msgs.is_empty()
            || !msgs.iter().all(message)
            || map.get("tools").is_some_and(|t| {
                t.as_array().is_none_or(|t| {
                    t.is_empty()
                        || t.len() > 32
                        || t.iter()
                            .any(|t| t["type"] != "function" || !t["function"]["name"].is_string())
                })
            })
        {
            return Err(bad);
        }
    } else if !map.get("prompt").is_some_and(Value::is_string) {
        return Err(bad);
    }
    if map
        .remove("max_completion_tokens")
        .is_some_and(|v| map.insert("max_tokens".into(), v).is_some())
    {
        return Err(bad);
    }
    let n = map.entry("max_tokens").or_insert(json!(context.min(1024)));
    if !n.as_u64().is_some_and(|n| n > 0 && n <= context as u64) {
        return Err(bad);
    }
    map.insert("model".into(), json!("shinka"));
    Ok(data)
}
async fn chat(State(api): State<Api>, Json(v): Json<Value>) -> Http<Response> {
    let mut body = payload(v, true, api.context)?;
    if api.effort_only && body["chat_template_kwargs"]["enable_thinking"] == false {
        body["reasoning_effort"] = json!("low");
    }
    relay(&api, "/v1/chat/completions", Some(body)).await
}
async fn complete(State(api): State<Api>, Json(v): Json<Value>) -> Http<Response> {
    relay(
        &api,
        "/v1/completions",
        Some(payload(v, false, api.context)?),
    )
    .await
}
async fn status(State(api): State<Api>) -> Json<Value> {
    let ready = relay(&api, "/health", None)
        .await
        .is_ok_and(|r| r.status().is_success());
    Json(
        json!({"ready":ready,"profile":api.profile,"context":api.context,"parameters":api.params,"tuning":api.tuning,"split":api.split}),
    )
}
fn view(mut list: Value) -> Json<Value> {
    if let Some(rows) = list.as_array_mut() {
        for row in rows {
            if let Some(o) = row.as_object_mut() {
                o.remove("path");
                o.remove("model");
                if o.get("result").is_some_and(|v| v.get("error").is_some()) {
                    o.remove("result");
                }
            }
        }
    }
    Json(list)
}
fn app(api: Api) -> Router {
    Router::new()
.route("/v1/chat/completions",post(chat))
.route("/v1/completions",post(complete))
.route("/v1/models",get(||async{Json(json!({"object":"list","data":[{"id":"shinka","object":"model","owned_by":"local"}]}))}))
.route("/health",get(|State(api):State<Api>|async move{relay(&api,"/health",None).await}))
.route("/api/status",get(status))
.route("/api/hardware",get(||async{Json(crate::hardware::report())}))
.route("/api/profiles",get(||async{Store::open().and_then(|db|db.profiles(None)).map(view).map_err(|_|StatusCode::INTERNAL_SERVER_ERROR)}))
.route("/api/models",get(||async{Store::open().and_then(|db|db.models()).map(view).map_err(|_|StatusCode::INTERNAL_SERVER_ERROR)}))
.route("/api/optimizations",get(||async{Store::open().and_then(|db|db.history(None)).map(view).map_err(|_|StatusCode::INTERNAL_SERVER_ERROR)}))
.layer(DefaultBodyLimit::max(1024*1024))
.layer(middleware::from_fn_with_state(api.clone(),authorize)).with_state(api)
}
fn security(o: &Options) -> Result<(Option<TlsAcceptor>, Option<Arc<String>>)> {
    if !o.bind.is_loopback()
        && (o.token_file.is_none() || o.tls_cert.is_none() || o.tls_key.is_none())
    {
        return Err("écoute réseau : --token-file, --tls-cert et --tls-key obligatoires".into());
    }
    let key = if let Some(p) = &o.token_file {
        if fs::metadata(p)?.permissions().mode() & 0o077 != 0 {
            return Err("protéger le fichier du jeton avec chmod 600".into());
        }
        let s = fs::read_to_string(p)?;
        let s = s.trim();
        if !(32..=512).contains(&s.len()) || !s.bytes().all(|b| b.is_ascii_graphic()) {
            return Err("jeton invalide (32 à 512 caractères ASCII sans espace)".into());
        }
        Some(Arc::new(format!("Bearer {s}")))
    } else {
        None
    };
    let tls = if let (Some(cert), Some(secret)) = (&o.tls_cert, &o.tls_key) {
        let chain =
            CertificateDer::pem_file_iter(cert)?.collect::<std::result::Result<Vec<_>, _>>()?;
        let config = ServerConfig::builder_with_provider(Arc::new(
            tokio_rustls::rustls::crypto::aws_lc_rs::default_provider(),
        ))
        .with_safe_default_protocol_versions()?
        .with_no_client_auth()
        .with_single_cert(chain, PrivateKeyDer::from_pem_file(secret)?)?;
        Some(TlsAcceptor::from(Arc::new(config)))
    } else {
        None
    };
    Ok((tls, key))
}
async fn serve_http(
    stream: impl tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static,
    router: Router,
    lifetime: Duration,
) {
    let mut http = hyper::server::conn::http1::Builder::new();
    http.timer(hyper_util::rt::TokioTimer::new())
        .header_read_timeout(Duration::from_secs(10));
    let connection = http.serve_connection(TokioIo::new(stream), TowerToHyperService::new(router));
    tokio::pin!(connection);
    let result = tokio::select! {
        result = &mut connection => result,
        _ = tokio::time::sleep(lifetime) => {
            // Retire this keep-alive connection after its in-flight response.
            connection.as_mut().graceful_shutdown();
            connection.await
        }
    };
    if let Err(error) = result {
        eprintln!("Shinka · connexion HTTP · {error}");
    }
}

pub fn serve(engine: Llama, o: Options) -> Result<Value> {
    let (tls, key) = security(&o)?;
    let guard = Store::open()?.lock_benchmark()?;
    let mut loaded = Loaded::load(&engine, o.profile)?;
    if let Some(n) = o.context {
        if n > loaded.context {
            return Err("contexte supérieur à celui du réglage, relancer optimize".into());
        }
        loaded.context = n;
    }
    o.tuning.apply(&mut loaded.candidate, &loaded.model)?;
    let c = &loaded.candidate;
    let split = crate::placement::split(&loaded.model, &c.json());
    let bytes = loaded.model["bytes"].as_u64().unwrap_or(0);
    let ram_estimate = if c.layers == 0 {
        bytes
    } else {
        let weight_on_gpu = split
            .as_ref()
            .and_then(|v| v["card_share"].as_f64())
            .unwrap_or(0.);
        (bytes as f64 * (1. - weight_on_gpu.clamp(0., 1.))) as u64
    };
    crate::memory::require_ram(crate::memory::SYSTEM_RESERVE, ram_estimate)?;
    if c.layers > 0
        && loaded.probe["detected_devices"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|d| d["id"] == c.device)
            .and_then(|d| crate::placement::available_bytes(d, None))
            .is_some_and(|free| free < 64 << 20)
    {
        return Err("VRAM insuffisante avant le chargement du modèle principal".into());
    }
    if o.activate {
        loaded.activate()?;
    }
    let dir = tempfile::Builder::new()
        .prefix("shinka-")
        .tempdir_in("/tmp")?;
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700))?;
    let socket = dir.path().join("model.sock");
    let api = Api {
        socket: socket.clone(),
        key,
        profile: loaded.id,
        context: loaded.context,
        split,
        params: c.json(),
        tuning: o.tuning.json(c),
        effort_only: loaded.model["metadata"]["general.architecture"] == "gpt-oss",
    };
    let mut cmd = Command::new(engine.0.with_file_name("llama-server"));
    for (name, _) in std::env::vars_os() {
        if name.as_encoded_bytes().starts_with(b"LLAMA_ARG_") {
            cmd.env_remove(name);
        }
    }
    cmd.env("LC_ALL", "C.UTF-8")
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .arg("-m")
        .arg(&loaded.path)
        .arg("--host")
        .arg(socket)
        .args([
            "--offline",
            "--no-webui",
            "--no-agent",
            "--no-slots",
            "--alias",
            "shinka",
            "--parallel",
            "1",
            "--no-context-shift",
            "--reasoning",
            "on",
            "--lazy-mode",
            "on",
        ])
        .args(o.tuning.active_args(c))
        .arg("--device")
        .arg(if c.device == "cpu" { "none" } else { &c.device })
        .arg("--threads")
        .arg(c.threads.to_string())
        .arg("--gpu-layers")
        .arg(c.layers.to_string())
        .arg("-c")
        .arg(loaded.context.to_string());
    if c.cpu_experts > 0 {
        cmd.arg("--n-cpu-moe").arg(c.cpu_experts.to_string());
    }
    if !c.flash {
        cmd.args(["--flash-attn", "off"]);
    }
    if c.cache == Cache::Host {
        cmd.arg("--no-kv-offload");
    }
    let parent = std::process::id();
    unsafe {
        cmd.pre_exec(move || {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            if libc::getppid() as u32 != parent {
                return Err(std::io::Error::from_raw_os_error(libc::ESRCH));
            }
            Ok(())
        });
    }
    let addr = SocketAddr::new(o.bind, o.port);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    runtime.block_on(async move{
let _guard=guard;
let mut term=signal(SignalKind::terminate())?;
let mut interrupt=signal(SignalKind::interrupt())?;
let listener=TcpListener::bind(addr).await?;
let mut child=cmd.spawn()?;
let router=app(api);
let permits=Arc::new(tokio::sync::Semaphore::new(32));
eprintln!("Shinka {}://{addr} · profil {}",if tls.is_some(){"https"}else{"http"},loaded.id);
loop{
tokio::select!{
_ = term.recv()=>break,
_ = interrupt.recv()=>break,
exit=child.wait()=>return Err(format!("arrêt de llama-server : {}",exit?).into()),
conn=listener.accept()=>{
let (stream,_)=conn?;
let Ok(permit)=permits.clone().try_acquire_owned() else{continue};
let tls=tls.clone();
let router=router.clone();
tokio::spawn(async move{
let _permit=permit;
let lifetime=Duration::from_secs(1800);
if let Some(tls)=tls{
if let Ok(Ok(stream))=tokio::time::timeout(Duration::from_secs(10),tls.accept(stream)).await{serve_http(stream,router,lifetime).await;}
}else{serve_http(stream,router,lifetime).await;}
});
}
}
}
child.kill().await?;
Ok(json!({"stopped":true}))
})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn finishes_sse_when_http_connection_reaches_its_lifetime() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join("model.sock");
        let engine = tokio::net::UnixListener::bind(&socket).unwrap();
        let fake_engine = tokio::spawn(async move {
            let (mut stream, _) = engine.accept().await.unwrap();
            let mut request = Vec::new();
            while !request.ends_with(b"\r\n\r\n") {
                request.push(stream.read_u8().await.unwrap());
            }
            stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\n\r\nc\r\ndata: ping\n\n\r\n").await.unwrap();
            tokio::time::sleep(Duration::from_millis(400)).await;
            stream.write_all(b"e\r\ndata: [DONE]\n\n\r\n0\r\n\r\n").await.unwrap();
        });
        let api = Api {
            socket,
            key: None,
            profile: 1,
            context: 32768,
            params: Value::Null,
            tuning: Value::Null,
            split: None,
            effort_only: false,
        };
        let router = Router::new().route(
            "/stream",
            get(move || async move { relay(&api, "/stream", None).await }),
        );
        let (mut client, server) = tokio::io::duplex(8192);
        client.write_all(b"GET /stream HTTP/1.1\r\nHost: localhost\r\n\r\n").await.unwrap();
        let serving = tokio::spawn(serve_http(server, router, Duration::from_millis(200)));
        let mut response = String::new();
        tokio::time::timeout(Duration::from_secs(3), client.read_to_string(&mut response))
            .await.unwrap().unwrap();
        assert!(response.contains("data: ping"), "{response}");
        assert!(response.contains("data: [DONE]"), "{response}");
        assert!(response.ends_with("0\r\n\r\n"), "{response}");
        fake_engine.await.unwrap();
        serving.await.unwrap();
    }
    #[test]
    fn rejects_bad_tools_media_and_unknown_models() {
        for body in [
            json!({"messages":[{"role":"user","content":[{"type":"image_url"}]}]}),
            json!({"messages":[{"role":"user","content":"Hi"}],"tools":[]}),
            json!({"messages":[{"role":"user","content":"Hi"}],"tools":[{"type":"mcp"}]}),
            json!({"messages":[{"role":"user","content":"Hi","tool_calls":[]}]}),
            json!({"messages":[{"role":"tool","content":"Hi"}]}),
            json!({"messages":[{"role":"user","content":"Hi"}],"chat_template_kwargs":{"x":1}}),
            json!({"messages":[{"role":"user","content":"Hi"}],"reasoning_effort":"max"}),
            json!({"prompt":"Hi","messages":[{"role":"user","content":"Hi"}],"tools":[]}),
            json!({"messages":[{"role":"user","content":"Hi"}],"model":"/tmp/other.gguf"}),
            json!({"messages":[{"role":"user","content":"Hi"}],"max_tokens":-1}),
        ] {
            assert!(payload(body, true, 512).is_err());
        }
    }
    #[test]
    fn relays_a_tool_exchange() {
        let body = json!({"tools":[{"type":"function","function":{"name":"read_file","parameters":{}}}],"messages":[
            {"role":"system","content":"S"},{"role":"user","content":"Hi"},
            {"role":"assistant","content":"","reasoning_content":"R","tool_calls":[{"id":"1","type":"function","function":{"name":"read_file","arguments":"{}"}}]},
            {"role":"tool","tool_call_id":"1","content":"text"}]});
        assert!(payload(body.clone(), true, 512).is_ok());
        let plain = json!({"messages":[{"role":"user","content":"Hi"}],"reasoning_effort":"none","timings_per_token":true});
        let plain = payload(plain, true, 512).unwrap();
        assert_eq!(plain["chat_template_kwargs"]["enable_thinking"], false);
        assert_eq!(plain["thinking_budget_tokens"], 0);
        assert!(plain.get("reasoning_effort").is_none());
        assert!(payload(json!({"prompt":"Hi","tools":body["tools"]}), false, 512).is_err());
    }
    #[test]
    fn normalizes_supported_requests() {
        let body = payload(
            json!({"prompt":"Once","max_completion_tokens":32,"stream":true}),
            false,
            512,
        )
        .unwrap();
        assert_eq!(body["model"], "shinka");
        assert_eq!(body["max_tokens"], 32);
    }
}
