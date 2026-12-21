"""Vérifie le serveur intégré avec un vrai moteur local préparé par memory-chat.sh."""
import json
import socket
import subprocess
import sys
import time
import urllib.error
import urllib.request


def check(base):
    def request(path, data=None, headers=None):
        body = None if data is None else json.dumps(data).encode()
        return urllib.request.urlopen(urllib.request.Request(base + path, data=body,headers=headers or {}),timeout=10)

    def open_api(op, data=None, args="", extra=None):
        headers = {"X-Shinka-Web":"1","Content-Type":"application/json",**(extra or {})}
        return request("/web-api?op="+op+args,data,headers)

    def api(op, data=None, args="", extra=None):
        with open_api(op,data,args,extra) as result:
            return json.load(result)

    def rejected(code, call):
        try:
            call()
        except urllib.error.HTTPError as error:
            assert error.code == code, error
        else:
            raise AssertionError(f"HTTP {code} attendu")

    deadline = time.monotonic() + 20
    while True:
        try:
            if api("status")["ready"]:
                break
        except OSError:
            pass
        assert time.monotonic() < deadline, "Moteur non prêt"
        time.sleep(.15)
    with request("/") as page:
        assert b"Shinka" in page.read()
        assert "frame-ancestors 'none'" in page.headers["Content-Security-Policy"]
    with request("/manifest.webmanifest") as manifest:
        assert json.load(manifest)["display"] == "standalone"
    with request("/icon.png") as icon:
        assert icon.read(8) == b"\x89PNG\r\n\x1a\n"
    rejected(403,lambda: request("/web-api?op=history"))
    rejected(403,lambda: api("new",{},extra={"Origin":"http://autre.test"}))
    rejected(403,lambda: api("history",extra={"Host":"autre.test:8799"}))
    rejected(404,lambda: api("model",{"profile":99999}))

    id = api("new",{},extra={"Origin":base})["id"]
    assert api("history")["rows"][0]["id"] == id
    assert api("memory")["rows"] == []
    with open_api("generate",{"id":id,"text":"Once upon a time","reasoning":"low","tokens":24}) as response:
        assert response.headers["Transfer-Encoding"] == "chunked"
        lines = [json.loads(line) for line in response]
    assert lines[0]["id"] == id and lines[-1]["done"] and not lines[-1]["error"], lines
    assert any(line.get("text") for line in lines), lines
    saved = api("discussion",args="&id="+id)["messages"]
    assert [m["role"] for m in saved] == ["user","assistant"], saved
    with open_api("generate",{"id":id,"text":"Continue","tokens":128}) as pending:
        assert json.loads(pending.readline())["id"] == id
        # Stop est idempotent si le modèle finit entre le premier fragment et cet appel.
        api("stop",{"id":id})
        assert json.loads(list(pending)[-1])["done"]
    api("delete",{"id":id})
    rejected(404,lambda: api("discussion",args="&id="+id))
    api("model",{"profile":0})
    while (status := api("status"))["ready"] or status["busy"]:
        assert time.monotonic() < deadline
        time.sleep(.1)
    api("model",{"profile":1})
    deadline=time.monotonic()+15
    while not api("status")["ready"]:
        assert time.monotonic()<deadline
        time.sleep(.1)
    api("model",{"profile":0})
    print("Web intégré : interface, origine, discussion, flux et moteur OK")


if __name__ == "__main__":
    with socket.socket() as sock:
        sock.bind(("127.0.0.1",0))
        port=sock.getsockname()[1]
    process=subprocess.Popen([sys.argv[1],"browser",str(port)])
    try:
        check(f"http://127.0.0.1:{port}")
    finally:
        process.terminate()
        process.wait(timeout=10)
