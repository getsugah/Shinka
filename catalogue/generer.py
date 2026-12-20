#!/usr/bin/python3 -I
"""Actualise catalogue.json : révision figée, tailles et SHA-256 publiés par Hugging Face.
Ordre de la liste : préférence choisie à la main, entre qualité et vitesse. Le premier modèle idéal est recommandé. Relire la différence avant publication."""
import json, pathlib, urllib.request

MODELES = [
    ("qwen4-35b", "Qwen4 35B", "Alibaba", "Le plus capable de la liste. Prévoir beaucoup de mémoire.",
     "unsloth/Qwen4-35B-A3B-GGUF", ["UD-Q4_K_M/Qwen4-35B-A3B-UD-Q4_K_M", "UD-IQ3_XXS/Qwen4-35B-A3B-UD-IQ3_XXS"]),
    ("gemma-4-26b", "Gemma 4 26B", "Google", "Polyvalent et rapide pour sa taille.",
     "unsloth/gemma-4-26B-A4B-it-GGUF", ["gemma-4-26B-A4B-it-UD-Q4_K_M", "gemma-4-26B-A4B-it-UD-Q3_K_M", "gemma-4-26B-A4B-it-UD-IQ3_XXS"]),
    ("qwen3.8-27b", "Qwen3.8 27B", "Alibaba", "Bon en raisonnement et en code. Lent s'il déborde de la carte graphique.",
     "unsloth/Qwen3.8-27B-GGUF", ["Qwen3.8-27B-UD-Q4_K_M", "Qwen3.8-27B-UD-Q3_K_XL", "Qwen3.8-27B-UD-IQ3_XXS"]),
    ("gpt-oss-20b", "gpt-oss 20B", "OpenAI", "Raisonnement et code, surtout en anglais.",
     "ggml-org/gpt-oss-20b-GGUF", ["gpt-oss-20b-MXFP4"]),
    ("gemma-4-12b", "Gemma 4 12B", "Google", "Polyvalent, pour une carte graphique de 10 à 12 Go.",
     "unsloth/gemma-4-12b-it-GGUF", ["gemma-4-12b-it-Q5_K_M", "gemma-4-12b-it-Q4_K_M"]),
    ("qwen3.5-9b", "Qwen3.5 9B", "Alibaba", "Bon équilibre, pour une carte graphique de 8 Go.",
     "unsloth/Qwen3.5-9B-GGUF", ["Qwen3.5-9B-Q5_K_M", "Qwen3.5-9B-Q4_K_M"]),
    ("gemma-4-e4b", "Gemma 4 E4B", "Google", "Léger, conçu pour les petites machines.",
     "unsloth/gemma-4-E4B-it-GGUF", ["gemma-4-E4B-it-Q4_K_M"]),
    ("qwen3.5-4b", "Qwen3.5 4B", "Alibaba", "Le plus léger. Réponses plus simples.",
     "unsloth/Qwen3.5-4B-GGUF", ["Qwen3.5-4B-Q4_K_M"]),
]
# Modèles à experts : restent rapides quand ils débordent de la carte graphique.
EXPERTS = {"qwen4-35b", "gemma-4-26b", "gpt-oss-20b"}
sortie = []
for ident, nom, editeur, resume, depot, versions in MODELES:
    with urllib.request.urlopen(f"https://huggingface.co/api/models/{depot}?blobs=true") as r:
        infos = json.load(r)
    if infos["gated"] or infos["cardData"]["license"] != "apache-2.0":
        raise SystemExit(f"{depot} : accès ou licence à revoir")
    fichiers = {s["rfilename"]: s for s in infos["siblings"]}
    choix = []
    for v in versions:
        noms = [n for n in sorted(fichiers) if n == v + ".gguf" or (n.startswith(v + "-0") and n.endswith(".gguf"))]
        if not noms:
            raise SystemExit(f"{depot} : {v} absent")
        choix.append({"name": v.split("/")[-1], "bytes": sum(fichiers[n]["size"] for n in noms),
                      "files": [{"path": n, "bytes": fichiers[n]["size"], "sha256": fichiers[n]["lfs"]["sha256"]} for n in noms]})
    sortie.append({"id": ident, "name": nom, "publisher": editeur, "summary": resume, "moe": ident in EXPERTS, "license": "Apache 2.0",
                   "repo": depot, "revision": infos["sha"], "variants": sorted(choix, key=lambda c: -c["bytes"])})
pathlib.Path(__file__).with_name("catalogue.json").write_text(json.dumps(sortie, ensure_ascii=False, indent=1) + "\n")
