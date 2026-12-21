"""Transactions, classement et restauration avec la CLI, dans deux comptes isolés."""
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import tempfile
import time

BIN = Path(__file__).resolve().parents[1] / "target/debug/shinka"


def run(home, op, ok=True, **fields):
    p = subprocess.run([BIN, "memory"], env={**os.environ, "XDG_DATA_HOME": str(home)},
                       input=json.dumps(dict(op=op, **fields)), capture_output=True, text=True)
    assert (p.returncode == 0) == ok, (op, p.stderr)
    return json.loads(p.stdout if ok else p.stderr)


def check(root):
    user, restored = root / "user", root / "restored"
    prefs = dict(category="sémantique", source="discussion/test/2")
    old = run(user, "add", content="Musubi sera bleu", **prefs)
    new = run(user, "add", content="Musubi sera vert", **prefs)
    assert new["status"] == "contradictoire"
    recall = dict(query="Musubi", budget=256, context=4096)
    assert run(user, "recall", **recall)["ids"] == []
    run(user, "edit", id=old["id"], content="Musubi sera bleu", status="obsolète", **prefs)
    run(user, "edit", id=new["id"], content="Musubi sera vert", status="actif", **prefs)
    found = run(user, "recall", **recall)
    assert found["ids"] == [new["id"]]
    for window in (64, 256, 16384):
        for budget in (0, 32, 256):
            block = run(user, "recall", **{**recall, "context":window, "budget":budget})["block"]
            assert len(block.encode()) <= min(window // 8, budget)
    candidate = run(user, "suggest", content="Je préfère les réponses concises", **prefs)
    assert candidate["status"] == "à vérifier"
    assert not run(user, "recall", **{**recall, "query":"concises"})["ids"]
    run(user, "delete", id=new["id"])
    assert not run(user, "recall", **recall)["ids"]
    run(user, "suggest", ok=False, content="Musubi sera vert", **prefs)
    run(user, "suggest", ok=False, content="Une reformulation différente", **prefs)
    archive = root / "backup.json"
    run(user, "export", path=str(archive))
    run(user, "export", ok=False, path=str(archive))
    assert archive.stat().st_mode & 0o077 == 0
    run(restored, "import", path=str(archive))
    assert run(restored, "list") == run(user, "list")
    run(restored, "suggest", ok=False, content="Musubi sera vert", **prefs)
    # Interrompre la vraie CLI après sa première écriture dans une restauration.
    dest = root / "interrupted"
    assert not run(dest, "list")["rows"]
    db = dest / "shinka/memory/personal.sqlite3"
    assert db.stat().st_mode & 0o077 == 0
    sample = run(user, "list")["rows"][0]
    notes = [{**sample, "id":f"{i:032x}", "content":f"note {i}"} for i in range(12000)]
    bulk = root / "bulk.json"
    bulk.write_text(json.dumps(dict(version=1, forgotten=[], notes=notes)))
    p = subprocess.Popen([BIN,"memory"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                         env={**os.environ, "XDG_DATA_HOME":str(dest)})
    p.stdin.write(json.dumps(dict(op="import",path=str(bulk))).encode())
    p.stdin.close()
    deadline = time.monotonic() + 5
    try:
        while not Path(str(db)+"-journal").exists():
            assert p.poll() is None and time.monotonic()<deadline
            time.sleep(.001)
    finally:
        p.kill()
        p.wait()
    assert run(dest,"list")["rows"] == []
    with sqlite3.connect(db) as con:
        assert con.execute("PRAGMA integrity_check").fetchone() == ("ok",)
    run(dest,"import",path=str(archive))
    assert run(dest,"list") == run(user,"list")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as temp:
        check(Path(temp))
    print("Mémoire SQLite OK")
