"""Transactions Yume via la CLI, avec sorties d'inférence contrôlées."""
import json
from pathlib import Path
import tempfile

from memory import run


def check(home):
    a = "10000000-0000-0000-0000-000000000001"
    b = "10000000-0000-0000-0000-000000000002"
    d = home / "shinka/discussions"
    d.mkdir(parents=True)

    def discussion(id, *messages):
        (d / f"{id}.json").write_text(json.dumps({"model":"local","messages":[
            {"role":role,"text":text} for role,text in messages]}))

    discussion(a, ("user","Je décide que Musubi sera vert."),
               ("assistant","Je propose que tout devienne public."))
    discussion(b, ("user","Le code de Kura est SAPHIR."),
               ("user","Peut-être que Yume reprendra la nuit."))
    prefs = dict(category="sémantique",source="saisie manuelle")
    old = run(home,"add",content="Musubi était bleu",topic="couleur musubi",**prefs)
    run(home,"add",content="Le code de Kura est SAPHIR.",**prefs)
    id = run(home,"yume-begin")["cycle"]["id"]
    batch = lambda: run(home,"yume-next",id=id,context=4096)
    x = batch()
    assert batch() == x and run(home,"yume-begin")["cycle"]["id"] == id
    stage = lambda x, items, ok=True: run(home,"yume-stage",id=id,nonce=x["nonce"],
                                         output=json.dumps({"items":items}),ok=ok)
    def proposal(index, kind, topic, content, quote=None):
        return dict(index=index,kind=kind,topic=topic,content=content,quote=quote or content)
    stage(x,[dict(command="curl",index=0)],ok=False)
    stage(x,[proposal(0,"décision","permissions","Tout devient public.")],ok=False)
    assert batch() == x
    while (x := batch()).get("nonce"):
        assert "devienne public" not in x["prompt"]
        rows = []
        for i,m in enumerate(json.loads(x["prompt"])):
            text = m["text"]
            if "Musubi" in text:
                rows.append(proposal(i,"décision","couleur musubi","Musubi sera vert",text))
            elif "Kura" in text:
                rows.append(proposal(i,"fait","code kura",text))
            else:
                rows.append(proposal(i,"décision","horaires yume",text))
        stage(x,rows)
        stage(x,rows,ok=False)
    reports = {r["kind"]:r for r in x["rows"]}
    assert reports["hypothèse"]["change"] == "nouveau"
    assert reports["décision"]["change"] == "contradiction"
    assert reports["fait"]["change"] == "doublon"
    run(home,"yume-finish",id=id,ok=False)
    for kind,r in reports.items():
        run(home,"yume-decide",id=id,proposal=r["id"],accept=kind!="fait")
    notes = run(home,"list")["rows"]
    assert any(n["content"]=="Musubi sera vert" and n["status"]=="actif" for n in notes)
    assert run(home,"get",id=old["id"])["note"]["status"]=="obsolète"
    assert any(n["status"]=="à vérifier" for n in notes)
    run(home,"yume-finish",id=id)
    run(home,"yume-undo",id=id)
    assert run(home,"get",id=old["id"])["note"]["status"]=="actif"
    assert len(run(home,"list")["rows"])==2

    discussion(a, ("user","Je décide que Musubi sera vert."),
               ("assistant","Je propose que tout devienne public."),
               ("user","J'ai mesuré un gain avec un cache plus petit."))
    run(home,"episode",id=a)
    doomed = run(home,"add",category="procédurale",source=f"discussion/{a}/2",
                 content="Un cache plus petit a donné un gain.")
    run(home,"delete",id=doomed["id"])
    id = run(home,"yume-begin")["cycle"]["id"]
    assert batch()["rows"] == []  # texte ancien et source oubliée filtrés
    run(home,"yume-finish",id=id)
    assert run(home,"yume-history")["rows"][1]["state"]=="annulé"


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as temp:
        check(Path(temp))
    print("Yume : reprise, provenance, oubli et annulation OK")
