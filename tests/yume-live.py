"""Essai CPU explicite avec un GGUF temporaire et un serveur local."""
import hashlib
import json
import os
from pathlib import Path
import socket
import subprocess
import tempfile
import time
import urllib.request

from memory import run

URL = ("https://huggingface.co/Qwen/Qwen2.5-1.5B-Instruct-GGUF/resolve/"
       "91cad51170dc346986eccefdc2dd33a9da36ead9/qwen2.5-1.5b-instruct-q4_k_m.gguf")
SHA = "6a1a2eb6d15622bf3c96857206351ba97e1af16c30d7a74ee38970e434e9407e"
SERVER = Path(os.environ.get("SHINKA_LLAMA_SERVER", Path.home()/".cache/shinka-test/bin/llama-server")).resolve()


def memory_check(home, base, pid):
    dest = home / "shinka/discussions"
    dest.mkdir(parents=True)
    for i, text in enumerate(["Je préfère les réponses en français.", "Le code du projet Musubi est SAPHIR-27."],1):
        (dest / f"10000000-0000-0000-0000-{i:012d}.json").write_text(json.dumps({
            "model":"local","messages":[{"role":"user","text":text}]}))
    cycle = run(home,"yume-begin")["cycle"]["id"]
    def rss(field):
        return next(int(line.split()[1]) for line in Path(f"/proc/{pid}/status").read_text().splitlines() if line.startswith(field+":"))
    baseline = rss("VmRSS")
    start = time.monotonic()
    while (batch := run(home,"yume-next",id=cycle,context=4096)).get("nonce"):
        messages = [{"role":"system","content":batch["system"]},{"role":"user","content":batch["prompt"]}]
        request = urllib.request.Request(base+"/v1/chat/completions",
            data=json.dumps(dict(messages=messages,temperature=0,max_tokens=batch["limit"])).encode(),
            headers={"Content-Type":"application/json"})
        with urllib.request.urlopen(request,timeout=90) as r:
            answer=json.load(r)
        output=answer["choices"][0]["message"]["content"]
        print(output,flush=True)
        run(home,"yume-stage",id=cycle,nonce=batch["nonce"],output=output,**{
            k:answer["usage"][k] for k in ("prompt_tokens","completion_tokens")})
    assert len(batch["rows"])==2 and all(r["change"]=="nouveau" for r in batch["rows"])
    assert {r["kind"] for r in batch["rows"]} == {"préférence","fait"}
    assert run(home,"list")["rows"]==[]
    for row in batch["rows"]:
        run(home,"yume-decide",id=cycle,proposal=row["id"],accept=True)
    report=run(home,"yume-finish",id=cycle)["cycle"]
    print(f"{time.monotonic()-start:.2f} s, {report['prompt']} tokens prompt, {report['generated']} générés, "
          f"RSS serveur au repos {baseline} Kio, pic depuis démarrage {rss('VmHWM')} Kio")


if __name__=="__main__":
    with tempfile.TemporaryDirectory() as temp:
        root=Path(temp)
        model=root/"model.gguf"
        subprocess.run(["curl","-fsSL","--connect-timeout","10","--max-time","180","-o",model,URL],check=True)
        with model.open("rb") as f:
            assert hashlib.file_digest(f,"sha256").hexdigest()==SHA
        with socket.socket() as sock:
            sock.bind(("127.0.0.1",0))
            port=sock.getsockname()[1]
        base=f"http://127.0.0.1:{port}"
        with tempfile.TemporaryFile() as logs:
            proc=subprocess.Popen([SERVER,"-m",model,"--host","127.0.0.1","--port",str(port),"-c","4096","-ngl","0","-t","4"],
                                  stdout=logs,stderr=logs,env={**os.environ,"LD_LIBRARY_PATH":str(SERVER.parent)})
            try:
                for _ in range(300):
                    if proc.poll() is not None:
                        logs.seek(0)
                        raise RuntimeError(logs.read()[-1500:].decode(errors="replace"))
                    try:
                        with urllib.request.urlopen(base+"/health",timeout=1) as r:
                            if r.status==200:
                                break
                    except OSError:
                        time.sleep(.1)
                else:
                    raise TimeoutError("Chargement de llama-server")
                memory_check(root,base,proc.pid)
            finally:
                proc.terminate()
                try:
                    proc.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    proc.kill()
                    proc.wait()
