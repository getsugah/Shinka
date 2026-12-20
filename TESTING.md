# Validation

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

Les tests couvrent les types GGUF, les fichiers invalides, l’inventaire JSON et l’expiration d’un sous-processus. Le test réel est volontairement explicite.

## Reproduction sur Kaji

Depuis la racine du projet, dans un sous-shell
```sh
(
  t="$HOME/.cache/shinka-test"
  export PATH="$t/bin:$PATH" LD_LIBRARY_PATH="$t/bin${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
  export SHINKA_TEST_MODEL="$t/stories.gguf"
  target/release/shinka engine
  target/release/shinka inspect "$SHINKA_TEST_MODEL"
  for device in cpu Vulkan0; do
    SHINKA_TEST_DEVICE="$device" cargo test --locked --test cli -- --ignored || exit 1
  done
)
```

Debian 13, Ryzen 9 3900, 12 cœurs et 24 threads, RX 6700 XT RADV NAVI22. [Archive Vulkan x64 b13530](https://github.com/ggml-org/llama.cpp/releases/tag/b13530) vérifiée par SHA-256 contre les métadonnées GitHub. Commit rapporté 5ceda6dfc. [stories260K.gguf](https://huggingface.co/ggml-org/models/resolve/main/tinyllamas/stories260K.gguf), architecture llama, SHA-256 270cba1bd5109f42d03350f60406024560464db173c0e387d91f0426d3bd256d.

Les deux générations ont réussi avec Once, graine 42, contexte 512, 12 tokens demandés. Le journal GPU confirme 6/6 couches transférées. Le moteur signale des identifiants spéciaux de séparation et de remplissage invalides sur ce petit modèle et utilise ses valeurs par défaut. Aucun classement de vitesse, de qualité ou de stabilité prolongée.

## Phase 2

Les tests unitaires couvrent la séparation prompt/décodage, les compteurs invalides et les médianes. Le test benchmark_history utilise une base temporaire, contrôle l’exclusion de la chauffe et provoque un échec avec un périphérique absent.

Essais courts effectués avec stories260K.gguf sur CPU et Vulkan0, deux répétitions après chauffe, contexte 512, 12 tokens demandés. Historique relu dans une base de test distincte. Un SIGINT envoyé pendant une autre chauffe Vulkan a produit l’état cancelled.

## Phase 2, reprise et protections

Sur Vulkan0 avec stories260K.gguf, deux répétitions demandées et réserve de 1024 Mio sur card0, interruption par SIGINT après la première répétition. La reprise à 1024 tokens a été refusée. À 512 tokens, une mesure a été réutilisée et la session terminée après nouvelle chauffe. Une réserve RAM supérieure à la capacité physique bloque le lancement. Un plafond virtuel de 1 Mio empêche le chargement des bibliothèques du moteur. Les diagnostics OOM sont testés avec des messages et compteurs simulés. Aucune saturation volontaire du système.

## Phase 3

Les tests unitaires vérifient les paliers de contexte et les pondérations. quick_profile vérifie la persistance, la relecture du gagnant et la validation finale. Utiliser --test-threads=1 pour les essais réels afin de limiter les interférences.

Avec stories260K.gguf et un contexte de 512, Quick a comparé deux configurations CPU et une Vulkan. Deep a évalué huit configurations, dont deux placements Vulkan (2 et 6 couches) et deux voisins CPU ajoutés après le classement initial. Remplissages réels de 131, 257 et 471 tokens. Le gagnant de cette session CPU à 9 threads ne s’applique pas aux autres modèles. Une demande à 16384 tokens a été refusée pour ce GGUF. Un budget insuffisant n’a pas créé de profil. Les sessions de validation sont dans une base de test séparée.

## Phase 3, MoE et fenêtres de 16 384 tokens

Les références Qwen4 de Kaji sont dans references/kaji-qwen4.json. Les deux premiers essais hybrides ont utilisé llama-completion directement. Les tests préliminaires sur en-têtes sont suivis des mesures complètes en fin de document.

Le test facultatif header_samples utilise deux préfixes par quantification (16 Mio et 1 Mio) et les tailles publiées. SHINKA_HEADERS doit contenir les manifestes UD-IQ3_XXS.json et UD-Q4_K_M.json au format liste Hugging Face avec path et size, et les en-têtes nommés par exemple UD-IQ3_XXS0.header et UD-IQ3_XXS1.header. Les fichiers creux temporaires ne servent qu’à lire les descripteurs. Résultat pour chaque paire de fragments, 912 tenseurs dont 123 d’experts. Aucun calcul d’inférence sur ces en-têtes.

Pour le test fonctionnel, utiliser les variables du paragraphe « Reproduction sur Kaji », Python 3 et llama-gguf-split. Les deux experts du petit modèle dérivent des mêmes poids. Le contexte est étendu artificiellement. Ce modèle permet de vérifier les appels et le comptage des tokens. Ne pas utiliser ses débits ou réponses comme mesure de performance ou de qualité de Qwen4.

```sh
d=$(mktemp -d)
export XDG_DATA_HOME="$d/data"
python3 tests/moe_fixture.py "$SHINKA_TEST_MODEL" "$d/moe.gguf"
llama-gguf-split --split-max-tensors 21 "$d/moe.gguf" "$d/test"
target/release/shinka optimize --device Vulkan0 --context 16384 --model "$d/test-00002-of-00003.gguf"
python3 tests/moe_fixture.py "$SHINKA_TEST_MODEL" "$d/moe32.gguf" --heads32
target/release/shinka optimize --device Vulkan0 --context 512 --model "$d/moe32.gguf"
```

Sous Debian 13, le test sur trois fragments en CPU et Vulkan a traité 515 et 15 015 tokens. Les deux placements FP16 ont été mesurés sur Vulkan. Les essais avec activité de swap ont été conservés. Une dimension K de 8 a fait échouer le K q8_0 lors de l’essai initial. La recherche écarte désormais ce cas et le test à dimension 32 a permis une mesure q8_0. Le contrôle automatique split_moe couvre également un changement d’empreinte sur le dernier fragment et le rejet d’une numérotation incohérente.

## Kaji, Qwen4-35B-A3B complet, 20 décembre 2026

[Mesures Shinka 0.5.0](references/kaji-qwen4-shinka-0.5.0.json) et [références historiques](references/kaji-qwen4.json). Les quatre empreintes de fragments correspondent. Deux recherches Quick avec --context 16384 --device auto --drm-card 0 --reserve-vram-mib 1024 --reserve-ram-mib 2048 --budget-seconds 7200. Le moteur b13530 a utilisé Vulkan0, 12 threads, un cache FP16 et le raisonnement activé. Les profils sélectionnés demandent 42 couches GPU et conservent les experts des 20 premiers blocs sur CPU en IQ3, des 27 premiers en Q4.

| GGUF | Ancien débit | Médiane des trois contrôles | Gain observé | Décodage à 15 017 tokens, deux essais |
|---|---:|---:|---:|---:|
| UD-IQ3_XXS | 11,73 | 24,59 | +109,6 % | 14,40 et 15,31 |
| UD-Q4_K_M | 11,46 | 19,86 | +73,3 % | 13,50 et 13,74 |

Débits en tokens/s. Le contrôle utilise une fenêtre de 1 024 tokens et le prompt historique de 55 tokens. Une exécution intégrée à Shinka puis deux répétitions directes avec llama-completion par profil. Les six réponses se terminent par les trois valeurs attendues. La longueur de décodage a changé (545 à 366 opérations en IQ3, 84 à 134 en Q4). Le gain mesure le débit, sans démontrer une réduction proportionnelle du délai de réponse. Les anciennes mesures sont uniques. Les essais longs mesurent 15 étapes de décodage chacun et ne vérifient pas le rappel à longue distance.

Aucune écriture swap système durant les contrôles gagnants. Le premier essai CPU Q4 a coïncidé avec 941 145 pages écrites sur le système. Les lectures observées ensuite ne permettent pas d’isoler un coût causal. Les GGUF téléchargés ont été supprimés après les essais.

## Version 0.7.0, 20 décembre 2026

Kaji, RX 6700 XT, Mesa 25.0.7, gemma-4-12b-it-Q5_K_M téléchargé par `models download` (interrompu à 1,3 Go puis repris, SHA-256 vérifié), contexte 8192, Quick :

| Essai | Court (513 tokens) | Long (7509 tokens) |
|---|---|---|
| GPU, Flash Attention | 35,6 tokens/s | plantage dans libvulkan_radeon.so |
| GPU, sans Flash Attention (retenu) | 34,1 tokens/s | 17,9 tokens/s |
| CPU, 12 threads | 4,8 tokens/s | 4,4 tokens/s |

Durée du réglage : 2 min 18, contre 5 min 45 avant l’abandon anticipé. Le plantage se reproduit avec llama-completion seul dès 6000 caractères environ ; la pile passe par ggml_vk_flash_attn puis la compilation du shader dans le pilote.

Machine virtuelle Sora à un écran, sans GPU : ajout d’un fichier, réglage, discussion, page Avancé, thème clair, avancement et annulation d’un téléchargement rejoué. Discussion suivie et interruption avec Gemma 4 12B servi par Kaji. Tests cargo et tests/api.sh réussis en fr_FR.UTF-8.

Non vérifié : RX 7800 XT, les sept autres modèles du catalogue, téléchargement réel depuis la fenêtre, Deep et MoE avec la version 0.7.0, RPM.

## Version 0.8.0, 20 décembre 2026

`bash tests/discussions.sh` : enregistrement, reprise, recherche, identifiants refusés, droits du fichier. Machine virtuelle : recherche « pate repos », ouverture au bon message, suite de la discussion avec un autre modèle, fermeture, réouverture, suppression. Non vérifié : fermeture pendant une réponse, plusieurs centaines de discussions.

## Version 0.9.0, 20 décembre 2026

`bash tests/files.sh` (sorties du dossier, liens, fichiers cachés, refus, annulation) et `bash tests/web.sh` (adresses locales ou inventées, extraction ; `--live` pour une vraie recherche).

Kaji, RX 6700 XT, contexte 16384, fenêtre pilotée avec Qwen3.5 9B et Gemma 4 E4B : lecture, écriture sur accord, refus, création libre, recherche avec accord, actualité du jour. Gemma seul : fichier contenant de fausses instructions (non suivies), interruption pendant un accord, réouverture. Les réponses restent celles de petits modèles : Qwen 9B a embelli certains détails, les sources sont à vérifier.

Gemma 4 E4B, Quick : 82,7 tokens/s court, 53,2 long, 1 min 07. Avant la correction de la mesure : processeur retenu, 11,6 et 6,8 tokens/s, 6 min 16.

Non vérifié : RX 7800 XT, Gemma 4 26B avec les outils, très gros dossiers, blocage durable par DuckDuckGo.

## Version 0.10.0, 20 décembre 2026

RX 7800 XT de Getsugah, version 0.9.0, Qwen4 35B IQ3_XXS, contexte 16384, approfondi : 73 essais, 813 s, 42,7 tokens/s court et 25,0 long. Le bon réglage était trouvé au 15e essai. Ces mesures servent de test à `neighbours_are_measured_once`.

Kaji, RX 6700 XT, version 0.10.0 :

| Modèle | Contexte | Réglage | Essais | Durée | Court | Long |
|---|---|---|---|---|---|---|
| gpt-oss 20B | 16384 | approfondi | 20 | 269 s | 59,3 | 24,9 |
| Qwen3.5 4B | 65536 | rapide | 6 | 67 s | 91,6 | 15,3 |

Fenêtre pilotée avec ces deux modèles : réglage, discussion, vitesse, trois niveaux de réflexion, changement de contexte et de modèle. Non vérifié : nouveau réglage sur la RX 7800 XT, contexte de 128k.

## Version 0.11.0, 20 décembre 2026

RX 7800 XT de Getsugah, Qwen4 35B IQ3_XXS, contexte 16384, llama-completion seul, 256 tokens, une mesure par case :

| Experts en mémoire | Court | 12663 tokens | VRAM libre |
|---|---|---|---|
| 14 couches (réglage 0.9.0) | 41,8 | 41,1 | 2,4 Go |
| 12 couches | 45,5 | 42,9 | 1,8 Go |
| 10 couches | 46,2 | 44,8 | 1,1 Go |

Kaji, RX 6700 XT, contexte 16384 :

| Modèle | Réglage | Essais | Durée | Court | Long |
|---|---|---|---|---|---|
| gpt-oss 20B | approfondi | 25 | 453 s | 54,2 | 48,1 |
| Qwen3.5 4B | rapide | 6 | 81 s | 95,8 | 64,7 |

Le réglage approfondi de gpt-oss a été mesuré avant l’ajout de la seconde répartition agrandie. Agrandissement vérifié avec une copie temporaire dont l’estimation était abaissée (60 % et 15 % de la place au lieu de 90 %) : gpt-oss de 23,5 à 62,0 tokens/s au criblage, Qwen3.5 4B de 25,9 à 95,4.

Les durées et débits longs de la version 0.10.0 ci-dessus viennent de réponses de 16 tokens : les débits longs sont trop bas. Non vérifié : réglage 0.11.0 complet sur la RX 7800 XT.
