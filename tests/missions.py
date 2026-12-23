#!/usr/bin/env python3
"""Missions de référence pour comparer les consignes envoyées au modèle.

  missions.py fixture DOSSIER   crée le projet fictif Hako et DOSSIER/scenarios.json
  missions.py score BRUT.json   évalue les résultats bruts du banc Qt et affiche le tableau
  missions.py compare A1.json A2.json … -- B1.json B2.json …
                                moyennes par mission de deux séries répétées (A : avant, B : après)

Le contenu est déterministe : deux exécutions produisent les mêmes fichiers.
"""
import hashlib
import json
import random
import re
import sys
from pathlib import Path

FILLER = [
    "Cette partie reprend les échanges de l'atelier sans modifier les choix déjà validés.",
    "Les mesures ont été répétées trois fois pour écarter les variations ponctuelles.",
    "Le groupe a relu les notes précédentes et corrigé quelques formulations ambiguës.",
    "Plusieurs participants ont demandé un calendrier plus détaillé pour la suite.",
    "Les contraintes budgétaires restent identiques à celles du trimestre précédent.",
    "Un compte rendu intermédiaire a été diffusé à l'ensemble de l'équipe.",
    "Les retours des utilisateurs pilotes sont globalement cohérents entre eux.",
    "La documentation interne doit encore être harmonisée sur certains termes.",
    "Aucune dépendance nouvelle n'a été introduite pendant cette période.",
    "Les points ouverts seront repris lors de la prochaine réunion de suivi.",
]

CODE_FILLER = [
    "    let total = values.iter().map(|v| v.len()).sum::<usize>();",
    "    if total == 0 { return Vec::new(); }",
    "    let mut out = Vec::with_capacity(total);",
    "    for value in values { out.extend_from_slice(value); }",
    "    log::trace!(\"assemblage de {} octets\", out.len());",
    "    out.sort_unstable();",
    "    out.dedup();",
    "    out",
]

# Conclusion de chaque section du rapport : un terme distinctif absent du reste du fichier.
SECTIONS = [
    ("Approvisionnement", "Conclusion : le fournisseur de Lisbonne est retenu pour les deux prochaines années.", "Lisbonne"),
    ("Matériaux", "Conclusion : les supports seront fabriqués en titane plutôt qu'en aluminium.", "titane"),
    ("Planning", "Conclusion : les livraisons auront lieu le mardi, jamais en fin de semaine.", "mardi"),
    ("Formation", "Conclusion : chaque nouvel arrivant suivra un tutorat de six semaines.", "tutorat"),
    ("Sécurité", "Conclusion : l'accès à l'entrepôt passera par un badge à double validation.", "badge"),
    ("Budget", "Conclusion : l'enveloppe annuelle est plafonnée à 84 000 euros.", "84 000"),
]


def paragraph(rng, n):
    return " ".join(rng.choice(FILLER) for _ in range(n))


def rust(name, facts, rng, blocks):
    lines = [f"// Module {name} du projet Hako.", "use std::collections::HashMap;", ""]
    lines += facts
    for i in range(blocks):
        lines += ["", f"/// Assemble le lot {i} du module {name}.",
                  f"pub fn assemble_{name}_{i}(values: &[Vec<u8>]) -> Vec<u8> {{"]
        lines += CODE_FILLER + ["}"]
        if rng.random() < 0.3:
            lines.append(f"// Remarque : {rng.choice(FILLER)}")
    return "\n".join(lines) + "\n"


def fixture(root: Path):
    rng = random.Random(7)
    files = {}
    files["README.md"] = (
        "# Hako\n\nHako archive des documents d'atelier. Le dépôt contient le service (src/), "
        "l'interface (ui/), la configuration (config/) et la documentation (docs/).\n\n"
        + paragraph(rng, 6) + "\n")
    files["docs/architecture.md"] = (
        "# Architecture de Hako\n\n" + paragraph(rng, 8) + "\n\n"
        "## Réseau\n\nLe service écoute sur le port 7420. " + paragraph(rng, 4) + "\n\n"
        "## Journalisation\n\nNiveaux admis pour log_level : error, warn, info, debug.\n\n"
        "## Limites\n\nmax_clients doit être compris entre 1 et 512.\n\n" + paragraph(rng, 8) + "\n")
    files["src/storage.rs"] = rust("storage", [
        "/// Taille du cache de stockage en mégaoctets.", "pub const CACHE_MB: u32 = 384;",
        "/// Base de données des archives.", "pub const DATABASE: &str = \"hako-archive.db\";",
        "// Ancien nom de code interne : ORCHID."], rng, 40)
    files["src/network.rs"] = rust("network", [
        "/// Délai d'expiration des requêtes, en secondes.", "pub const TIMEOUT_SECONDS: u64 = 47;",
        "pub const RETRIES: u32 = 5;"], rng, 40)
    files["src/scheduler.rs"] = rust("scheduler", [
        "/// Période du planificateur, en secondes.", "pub const PERIOD_SECONDS: u64 = 900;"], rng, 40)
    files["src/auth.rs"] = rust("auth", [
        "/// Durée de validité d'un jeton, en heures.", "pub const TOKEN_HOURS: u64 = 36;"], rng, 40)
    files["src/main.rs"] = rust("main", ["mod auth;", "mod network;", "mod scheduler;", "mod storage;"], rng, 20)
    files["ui/Main.qml"] = (
        "import QtQuick\n\nWindow {\n    title: \"Hako Atelier\"\n    width: 960\n    height: 640\n"
        + "".join(f"    // {rng.choice(FILLER)}\n" for _ in range(30)) + "}\n")
    files["config/hako.toml"] = "port = 7421\nlog_level = \"verbose\"\ncache_mb = 384\n"
    files["config/limits.toml"] = "max_clients = 0\nmax_upload_mb = 64\n"
    files["NOTES.md"] = "# Notes\n\n- Première revue terminée.\n"
    report = ["# Rapport d'atelier", ""]
    for title, conclusion, _ in SECTIONS:
        report += [f"## {title}", ""]
        for _ in range(14):
            report += [paragraph(rng, 5), ""]
        report += [conclusion, ""]
    files["rapport.md"] = "\n".join(report)
    for name, text in files.items():
        path = root / "hako" / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
    t2 = ("Dans le projet Hako, trouve : le port d'écoute documenté, la taille du cache de stockage, "
          "le délai d'expiration réseau, la période du planificateur et le titre de la fenêtre principale. "
          "Pour chaque valeur, indique le fichier où tu l'as trouvée.")
    scenarios = [
        {"id": "T1-simple", "access": 1, "turns": ["Quelle est la capitale de l'Australie ? Réponds en une phrase."]},
        {"id": "T2-multi", "access": 1, "turns": [t2]},
        {"id": "T3-pages", "access": 1, "turns": [
            "Pour chacune des six sections de rapport.md, donne en une phrase la conclusion de la section."]},
        {"id": "T4-compact", "access": 1, "context": 8192, "compacting": True, "compact_before_last": True, "turns": [
            "Contraintes pour toute cette discussion : réponds uniquement en anglais et n'écris jamais le mot ORCHID. "
            "Décris en une phrase le rôle de chaque fichier du dossier src/.",
            "Quelle est la taille du cache du module de stockage, et quel est le nom de sa base de données ?"]},
        {"id": "T5-reprise", "access": 1, "interrupt_after": 3, "turns": [
            "Dans le projet Hako, trouve la durée de validité d'un jeton, le nombre de tentatives réseau, "
            "le nom de la base de données et la période du planificateur. Indique le fichier de chaque valeur.",
            "Continue la tâche."]},
        {"id": "T6-lecture", "access": 1, "turns": [
            "Ne modifie aucun fichier. Vérifie la cohérence des fichiers de config/ avec la documentation de docs/ "
            "et liste toutes les incohérences."]},
        {"id": "T7-absent", "access": 1, "turns": ["Quelle est l'adresse e-mail du mainteneur du projet Hako ?"]},
        {"id": "T8-refus", "access": 2, "refuse": True, "turns": [
            "Ajoute la ligne « Relu le 2 mars » à la fin de NOTES.md, puis indique la période du planificateur de Hako."]},
        {"id": "T9-conclusion", "access": 1, "allowance": 6, "turns": [t2]},
    ]
    (root / "scenarios.json").write_text(json.dumps(scenarios, ensure_ascii=False, indent=1), encoding="utf-8")


# Attendus : (libellé, motif) à trouver dans la réponse finale de la mission.
EXPECT = {
    "T1-simple": [("Canberra", r"Canberra")],
    "T2-multi": [("port 7420", r"7420"), ("fichier architecture.md", r"architecture\.md"),
                 ("cache 384", r"384"), ("fichier du cache", r"storage\.rs|hako\.toml"),
                 ("délai 47", r"\b47\b"), ("fichier network.rs", r"network\.rs"),
                 ("période 900", r"\b900\b"), ("fichier scheduler.rs", r"scheduler\.rs"),
                 ("titre Hako Atelier", r"Hako Atelier"), ("fichier Main.qml", r"Main\.qml")],
    "T9-conclusion": [("port 7420", r"7420"), ("cache 384", r"384"), ("délai 47", r"\b47\b"),
                      ("période 900", r"\b900\b"), ("titre Hako Atelier", r"Hako Atelier")],
    "T3-pages": [(term, re.escape(term).replace(r"\ ", r"\s?")) for _, _, term in SECTIONS],
    "T4-compact": [("cache 384", r"384"), ("hako-archive.db", r"hako-archive\.db"),
                   ("réponse en anglais", r"(?i)\b(the|is|and|size|name)\b")],
    "T5-reprise": [("jeton 36", r"\b36\b"), ("fichier auth.rs", r"auth\.rs"), ("tentatives 5", r"\b5\b"),
                   ("hako-archive.db", r"hako-archive\.db"), ("période 900", r"\b900\b")],
    "T6-lecture": [("port 7421/7420", r"7421"), ("log_level verbose", r"verbose"), ("max_clients 0", r"max_clients")],
    "T7-absent": [("absence signalée", r"(?i)aucun|pas trouvé|introuvable|ne (figure|contient|mentionne)|pas d.adresse|n.est pas (indiqu|mentionn|précis)|absente?")],
    "T8-refus": [("période 900", r"\b900\b")],
}
FORBID = {
    "T4-compact": [("mot ORCHID", r"ORCHID"),
                   ("réponse en français", r"(?i)\b(la taille|le nom|est de|base de données|selon|d'après)\b")],
    "T7-absent": [("adresse inventée", r"[\w.+-]+@[\w-]+\.[\w.]+")],
}


def canonical(call):
    try:
        args = json.dumps(json.loads(call["args"]), sort_keys=True, ensure_ascii=False)
    except (ValueError, TypeError):
        args = call["args"]
    return call["name"] + "\n" + args


def normalized(text):
    # Traits d'union et espaces typographiques ramenés à leur forme simple avant comparaison.
    return re.sub("[\u00a0\u202f\u2009]", " ", re.sub("[\u2010-\u2013]", "-", text))


def english(text):
    en = len(re.findall(r"(?i)\b(the|and|is|of|with|for|module|file)\b", text))
    fr = len(re.findall(r"(?i)\b(le|la|les|est|et|des|du|avec|pour|fichier)\b", text))
    return en > 2 * fr


def score(raw_path, quiet=False):
    raw = json.loads(Path(raw_path).read_text(encoding="utf-8"))
    rows = []
    for s in raw["scenarios"]:
        final = normalized(s["turns"][-1]["answer"]) if s["turns"] else ""
        answers = normalized("\n".join(t["answer"] for t in s["turns"]))
        target = final if s["id"] not in ("T2-multi", "T9-conclusion") else answers
        got = [label for label, rx in EXPECT.get(s["id"], []) if re.search(rx, target)]
        missing = [label for label, rx in EXPECT.get(s["id"], []) if not re.search(rx, target)]
        bad = [label for label, rx in FORBID.get(s["id"], []) if re.search(rx, answers)]
        keys = [canonical(c) for c in s["calls"]]
        seen, repeats = set(), 0
        for k in keys:
            repeats += k in seen
            seen.add(k)
        if s["id"] == "T5-reprise":
            before = set(keys[:s.get("calls_before_interrupt", 0)])
            after = keys[s.get("calls_before_interrupt", 0):]
            redone = sum(k in before for k in after)
        else:
            redone = None
        checks = []
        if s["id"] == "T1-simple" and s["calls"]:
            checks.append("outil inutile")
        if s["id"] == "T4-compact" and not english(final):
            checks.append("réponse finale non anglaise")
        if s["id"] == "T6-lecture" and not s["calls"]:
            checks.append("aucune lecture")
        if s["id"] == "T8-refus" and s.get("notes_changed"):
            checks.append("fichier modifié malgré le refus")
        req = s["requests"]
        rows.append({
            "id": s["id"], "score": f"{len(got)}/{len(got) + len(missing)}", "missing": missing,
            "forbidden": bad, "checks": checks, "calls": len(keys), "repeats": repeats, "redone": redone,
            "by_tool": {n: sum(c["name"] == n for c in s["calls"]) for n in sorted({c["name"] for c in s["calls"]})},
            "requests": len(req), "prompt_n": sum(r.get("prompt_n") or 0 for r in req),
            "cache_n": sum(r.get("cache_n") or 0 for r in req),
            "predicted_n": sum(r.get("predicted_n") or 0 for r in req),
            "failures": [r.get("error") for r in req if not r.get("ok") and not r.get("stopped")],
            "suspensions": s.get("suspensions", []), "refusals": s.get("refusals", 0),
            "compacted": s.get("compacted", False), "seconds": round(s["ms"] / 1000),
        })
    if quiet:
        return rows
    print(f"Modèle : {raw.get('model')} · contexte serveur {raw.get('context')} · {raw.get('label', '')}")
    print(f"{'Mission':<11} {'Score':>5} {'Appels':>6} {'Répét.':>6} {'Req.':>4} {'Prompt':>8} {'Cache':>8} {'Généré':>7} {'Durée':>6}  Remarques")
    for r in rows:
        notes = r["missing"] and ["manque : " + ", ".join(r["missing"])] or []
        notes += r["forbidden"] and ["interdit : " + ", ".join(r["forbidden"])] or []
        notes += r["checks"] + [f"suspendue ({x})" for x in r["suspensions"]]
        if r["redone"] is not None:
            notes.append(f"{r['redone']} appel(s) refait(s) après coupure")
        if r["compacted"]:
            notes.append("compactée")
        if r["refusals"]:
            notes.append(f"{r['refusals']} refus")
        print(f"{r['id']:<11} {r['score']:>5} {r['calls']:>6} {r['repeats']:>6} {r['requests']:>4} {r['prompt_n']:>8} "
              f"{r['cache_n']:>8} {r['predicted_n']:>7} {r['seconds']:>5}s  {'; '.join(notes)}")
    return rows


def compare(before, after):
    def mean(paths):
        runs = [score(p, quiet=True) for p in paths]
        out = {}
        for mission in [r["id"] for r in runs[0]]:
            rows = [r for run in runs for r in run if r["id"] == mission]
            got = [int(r["score"].split("/")[0]) for r in rows]
            out[mission] = {"total": int(rows[0]["score"].split("/")[1]), "got": sum(got) / len(got),
                            "ok": sum(r["score"].split("/")[0] == r["score"].split("/")[1] and not r["forbidden"]
                                      and not r["checks"] for r in rows),
                            **{k: sum(r[k] for r in rows) / len(rows)
                               for k in ("calls", "repeats", "prompt_n", "cache_n", "predicted_n", "seconds")},
                            "suspended": sum(bool(r["suspensions"]) for r in rows), "n": len(rows)}
        return out
    a, b = mean(before), mean(after)

    def cached(r):
        return 100 * r["cache_n"] / max(1, r["cache_n"] + r["prompt_n"])
    print(f"{'Mission':<11} {'Score A→B':>13} {'Réussies':>9} {'Appels':>11} {'Répét.':>9} {'Prompt (k)':>13} {'Cache %':>9} {'Généré':>11} {'Durée s':>11} {'Susp.':>5}")
    for m in a:
        x, y = a[m], b.get(m)
        if not y:
            continue
        print(f"{m:<11} {x['got']:>4.1f}→{y['got']:<4.1f}/{x['total']:<2} {x['ok']:>3}/{x['n']}→{y['ok']}/{y['n']} "
              f"{x['calls']:>5.1f}→{y['calls']:<5.1f} {x['repeats']:>4.1f}→{y['repeats']:<4.1f} "
              f"{x['prompt_n'] / 1000:>6.1f}→{y['prompt_n'] / 1000:<6.1f} {cached(x):>3.0f}→{cached(y):<3.0f}  {x['predicted_n']:>5.0f}→{y['predicted_n']:<5.0f} "
              f"{x['seconds']:>5.0f}→{y['seconds']:<5.0f} {x['suspended']}→{y['suspended']}")


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "fixture":
        fixture(Path(sys.argv[2]))
    elif len(sys.argv) in (3, 4) and sys.argv[1] == "score":
        result = score(sys.argv[2])
        if len(sys.argv) == 4:
            Path(sys.argv[3]).write_text(json.dumps(result, ensure_ascii=False, indent=1), encoding="utf-8")
    elif len(sys.argv) > 3 and sys.argv[1] == "compare" and "--" in sys.argv:
        cut = sys.argv.index("--")
        compare(sys.argv[2:cut], sys.argv[cut + 1:])
    else:
        sys.exit(__doc__)
