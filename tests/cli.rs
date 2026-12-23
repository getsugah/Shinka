use serde_json::Value;
use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    os::unix::fs::PermissionsExt,
    process::Command,
    time::Duration,
};
fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_shinka"))
}
#[test]
fn hardware_json() {
    let out = cli().arg("hardware").output().unwrap();
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(v["cpu"]["logical"].as_u64().unwrap() > 0);
    assert!(v["gpus"].is_array());
}
#[test]
fn invalid_models() {
    for data in [b"fake".as_slice(), b"GGUF\x03\0\0\0", b"GGUF\x09\0\0\0"] {
        let mut f = tempfile::NamedTempFile::new().unwrap();
        f.write_all(data).unwrap();
        let out = cli().arg("inspect").arg(f.path()).output().unwrap();
        assert!(!out.status.success());
        assert!(serde_json::from_slice::<Value>(&out.stderr).unwrap()["error"].is_string());
    }
}
#[test]
fn download_url_installs_only_a_complete_gguf() {
    fn string(out: &mut Vec<u8>, value: &[u8]) {
        out.extend((value.len() as u64).to_le_bytes());
        out.extend(value);
    }

    // One f32 tensor, enough to exercise the real GGUF importer.
    let mut gguf = b"GGUF".to_vec();
    gguf.extend(3u32.to_le_bytes());
    gguf.extend(1u64.to_le_bytes());
    gguf.extend(1u64.to_le_bytes());
    string(&mut gguf, b"general.architecture");
    gguf.extend(8u32.to_le_bytes());
    string(&mut gguf, b"llama");
    string(&mut gguf, b"output.weight");
    gguf.extend(1u32.to_le_bytes());
    gguf.extend(1u64.to_le_bytes());
    gguf.extend(0u32.to_le_bytes());
    gguf.extend(0u64.to_le_bytes());
    gguf.resize(gguf.len().next_multiple_of(32) + 4, 0);

    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", server.local_addr().unwrap());
    let serve = std::thread::spawn(move || {
        for (request, body) in [
            ("/model.gguf?download=true", gguf.as_slice()),
            ("/page.gguf", b"<html>not a model</html>".as_slice()),
        ] {
            let (mut stream, _) = server.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut reader = BufReader::new(&stream);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            assert!(line.starts_with(&format!("GET {request} HTTP/")));
            loop {
                line.clear();
                if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                    break;
                }
            }
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            )
            .unwrap();
            stream.write_all(body).unwrap();
        }
    });

    let dir = tempfile::tempdir().unwrap();
    let run = |args: &[&str]| {
        cli()
            .env("XDG_DATA_HOME", dir.path())
            .env("NO_PROXY", "127.0.0.1")
            .env("no_proxy", "127.0.0.1")
            .args(args)
            .output()
            .unwrap()
    };
    let out = run(&[
        "models",
        "download-url",
        &format!("{base}/model.gguf?download=true"),
        "--progress",
    ]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let installed: Value = serde_json::from_slice(&out.stdout).unwrap();
    let path = std::path::Path::new(installed["path"].as_str().unwrap());
    assert_eq!(path.file_name().unwrap(), "model.gguf");
    assert!(path.is_file());
    assert!(String::from_utf8_lossy(&out.stderr).contains("\"stage\":\"verify\""));

    let out = run(&["models", "download-url", &format!("{base}/page.gguf")]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("GGUF"));
    let out = run(&["models", "download-url", "file:///etc/hosts"]);
    assert!(!out.status.success());
    assert_eq!(
        std::fs::read_dir(dir.path().join("shinka/models"))
            .unwrap()
            .count(),
        1
    );
    let out = run(&["models", "remove", &installed["id"].to_string()]);
    assert!(out.status.success());
    assert!(!path.exists());
    serve.join().unwrap();
}
#[test]
fn timeout() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("engine");
    std::fs::write(&script, "#!/bin/sh\nexec sleep 30\n").unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
    let out = cli()
        .arg("--engine")
        .arg(script)
        .arg("engine")
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("délai"));
}
#[test]
fn engine_ignores_the_user_locale() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("engine");
    std::fs::write(
        &script,
        "#!/bin/sh\necho \"$LC_ALL\" --device --gpu-layers --no-display-prompt --no-conversation --simple-io --verbose --list-devices\n",
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
    let out = cli()
        .env("LC_ALL", "fr_FR.UTF-8")
        .arg("--engine")
        .arg(script)
        .arg("engine")
        .output()
        .unwrap();
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(v["version"].as_str().unwrap().starts_with("C.UTF-8 "));
}
#[test]
#[ignore = "requires llama-completion and SHINKA_TEST_MODEL"]
fn real_inference() {
    let path = std::env::var("SHINKA_TEST_MODEL").unwrap();
    let dev = std::env::var("SHINKA_TEST_DEVICE").unwrap_or("cpu".into());
    let out = cli()
        .args([
            "generate", "--model", &path, "--prompt", "Once", "--tokens", "12", "--device", &dev,
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(!v["generation"]["text"].as_str().unwrap().trim().is_empty());
}

#[test]
#[ignore = "requires llama-completion and SHINKA_TEST_MODEL"]
fn benchmark_history() {
    let dir = tempfile::tempdir().unwrap();
    let path = std::env::var("SHINKA_TEST_MODEL").unwrap();
    let run = |args: &[&str]| {
        cli()
            .env("XDG_DATA_HOME", dir.path())
            .args(args)
            .output()
            .unwrap()
    };
    let out = run(&[
        "benchmark",
        "--model",
        &path,
        "--tokens",
        "12",
        "--repeats",
        "1",
    ]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let history = run(&["history", "1"]);
    let rows: Value = serde_json::from_slice(&history.stdout).unwrap();
    let row = &rows[0];
    assert_eq!(row["state"], "completed");
    assert_eq!(row["trials"].as_array().unwrap().len(), 2);
    assert_eq!(row["trials"][0]["warmup"], true);
    assert_eq!(
        row["result"]["median_decode_tps"],
        row["trials"][1]["decode_tps"]
    );
    assert!(!row["trials"][1]["samples"].as_array().unwrap().is_empty());
    assert!(
        !run(&["benchmark", "--model", &path, "--device", "missing"])
            .status
            .success()
    );
    let history = run(&["history", "2"]);
    let rows: Value = serde_json::from_slice(&history.stdout).unwrap();
    assert_eq!(rows[0]["state"], "failed");
    assert!(rows[0]["trials"][0]["error"].is_string());
}

#[test]
fn vram_guard_requires_explicit_card() {
    let out = cli()
        .args([
            "benchmark",
            "--model",
            "example.gguf",
            "--reserve-vram-mib",
            "512",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("--drm-card"));
}

#[test]
#[ignore = "requires llama-completion, llama-tokenize and SHINKA_TEST_MODEL"]
fn quick_profile() {
    let dir = tempfile::tempdir().unwrap();
    let path = std::env::var("SHINKA_TEST_MODEL").unwrap();
    let run = |args: &[&str]| {
        let out = cli()
            .env("XDG_DATA_HOME", dir.path())
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice::<Value>(&out.stdout).unwrap()
    };
    let report = run(&[
        "optimize",
        "--model",
        &path,
        "--context",
        "512",
        "--device",
        "cpu",
    ]);
    assert_eq!(report["prompt_tokens"].as_array().unwrap().len(), 2);
    assert_eq!(report["winner"], run(&["profiles", "list"])[0]["winner"]);
    assert_eq!(report, run(&["profiles", "show", "1"])["report"]);
    let history = run(&["history", "1"]);
    let trials = history[0]["trials"].as_array().unwrap();
    let final_trial = trials.last().unwrap();
    assert_eq!(final_trial["stage"], "validation");
    assert_eq!(final_trial["candidate"], report["winner"]["parameters"]);
    assert_eq!(final_trial["prompt_tokens"], report["prompt_tokens"][1]);
}

#[test]
fn incomplete_split_reports_missing_part() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("model-00002-of-00002.gguf");
    std::fs::write(&file, b"GGUF").unwrap();
    let out = cli().arg("inspect").arg(file).output().unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("model-00001-of-00002.gguf"));
}

#[test]
#[ignore = "requires stories260K.gguf, python3 and llama-gguf-split"]
fn split_moe() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("moe.gguf");
    assert!(Command::new("python3")
        .arg("tests/moe_fixture.py")
        .arg(std::env::var("SHINKA_TEST_MODEL").unwrap())
        .arg(&path)
        .status()
        .unwrap()
        .success());
    assert!(Command::new("llama-gguf-split")
        .args(["--split-max-tensors", "21"])
        .arg(&path)
        .arg(dir.path().join("split"))
        .output()
        .unwrap()
        .status
        .success());
    let file = |n| dir.path().join(format!("split-{n:05}-of-00003.gguf"));
    let inspect = |n| {
        let out = cli().arg("inspect").arg(file(n)).output().unwrap();
        assert!(out.status.success());
        serde_json::from_slice::<Value>(&out.stdout).unwrap()
    };
    let first = inspect(1);
    assert_eq!(first, inspect(3));
    assert_eq!(first["expert_tensor_count"], 15);
    assert_eq!(first["tensor_count"], 53);
    assert_eq!(first["metadata"]["llama.expert_used_count"], 1);
    let out = cli()
        .args(["generate", "--model"])
        .arg(file(2))
        .args(["--prompt", "Once", "--tokens", "8"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let mut f = std::fs::OpenOptions::new()
        .append(true)
        .open(file(3))
        .unwrap();
    f.write_all(&[0; 32]).unwrap();
    assert_ne!(first["sha256"], inspect(1)["sha256"]);
    std::fs::copy(file(3), file(2)).unwrap();
    assert!(!cli()
        .arg("inspect")
        .arg(file(1))
        .output()
        .unwrap()
        .status
        .success());
}
