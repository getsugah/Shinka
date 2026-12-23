# Validation

## Consolidation 0.19

Référence 0.18.5 et version modulaire sur Kaji, Debian 13 et llama.cpp b13530. `cargo test --locked` compte 36 réussites et 5 cas ignorés. Les contrôles natifs des discussions, de la lecture paginée et du web réussissent. Le parcours CLI/API charge un profil issu de l’autotuner, génère sur HTTP et TLS, et vérifie les restrictions du serveur. Les tests SQLite couvrent la mémoire et Yume, y compris reprise, oubli, provenance et annulation. Le banc Qt hors écran vérifie les discussions temporaires, les permissions et le budget d’outils. Un nouveau contrôle vérifie que le compactage transmet le résumé avec le message suivant.

Le parcours web utilise une génération réelle et vérifie le flux, les origines, l’historique et le pilotage du moteur. Shikō reste chargé au redémarrage du principal Vulkan et se décharge indépendamment. Avec Qwen2.5 1.5B Q4_K_M sur CPU, son RSS au repos est d’environ 1 760 Mio, la VRAM observée est nulle et aucun tick CPU n’est comptabilisé pendant une seconde. Avant/après, le débit du résident seul est de 29,46 / 29,23 tok/s et celui en génération simultanée de 29,66 / 27,67 tok/s. Une seule mesure par condition donne un contrôle de coexistence avec une variabilité non quantifiée.

Comparaison CLI CPU sur stories260K déjà en cache, même moteur, contexte 512, 128 tokens, cinq répétitions dans chacune des quatre séries intercalées. Les valeurs sont des médianes de série en tok/s.

| Mesure | 0.18.5 A1 | Modulaire B1 | Modulaire B2 | 0.18.5 A2 |
|---|---:|---:|---:|---:|
| Génération | 6 322 | 6 256 | 6 334 | 6 398 |
| Traitement du prompt | 46 377 | 46 377 | 46 377 | 45 714 |

L’écart entre les moyennes des deux médianes est de −1,0 % en génération et +0,7 % en traitement du prompt. Ce test contrôle le chemin de calcul headless sur un petit modèle. Il ne quantifie pas le coût à contexte long ni la latence perçue dans le bureau.

L’essai facultatif avec Qwen2.5 1.5B Q4_K_M reproduit le même échec sémantique sur la référence 0.18.5 et sur la version modulaire. Le modèle lit le fichier, la session se suspend après un appel et la conclusion est générée sans nouvel outil, mais le modèle ne restitue pas le code de contrôle exact. L’assertion demeure en place. Le GGUF téléchargé a été supprimé.

Les quatre DEB et les quatre RPM ont été construits. Les DEB extraits sur Debian 13 passent la vérification de démarrage Qt hors écran et le parcours CLI/API HTTP et TLS avec le moteur emballé. Les métadonnées et le contenu du RPM graphique confirment la présence des nouveaux modules QML et JavaScript. L’installation du RPM sur Fedora reste à tester.

## Missions de référence des consignes

`tests/missions.py` crée un projet fictif déterministe (Hako) et huit missions : question simple, analyse de plusieurs fichiers, lecture paginée, compactage forcé, coupure simulée puis reprise, lecture seule, information absente et refus d’accord. `SHINKA_MISSION_TEST_MODEL=/chemin/model.gguf SHINKA_MISSION_OUTPUT=résultat.json bash tests/memory-chat.sh` les exécute par le chemin QML et le bridge réels, avec un llama-server lancé avec les options de `src/server.rs`. La graine est fixée par `SHINKA_MISSION_SEED` et la température reste celle de la discussion. `SHINKA_MISSION_ARGS` complète les options du moteur, `SHINKA_MISSION_ONLY` restreint les missions et `SHINKA_MISSIONS_ONLY=1` saute les contrôles déterministes. Le contrôle déterministe mesure aussi la part de chaque requête qui reprend à l’identique le début de la précédente (au moins 30 % dans un contexte de 2 048). Dans les journaux de llama.cpp, `f_keep` indique la part du cache réellement conservée. T9 reprend la question de T2 avec six étapes pour forcer la suspension puis la conclusion. `missions.py score` évalue un résultat, `missions.py compare A… -- B…` compare deux séries.

`SHINKA_TRACE=/chemin/trace.jsonl` active dans le client Qt une ligne par requête d’inférence, avec la taille de la requête, la raison de fin, la durée et les compteurs `prompt_n`, `cache_n` et `predicted_n`. Aucun contenu de discussion n’y est écrit.

Sur Kaji, llama.cpp b13530, RX 6700 XT/Vulkan, contexte 16 384, trois graines par variante, Qwen3.5 9B Q4_K_M et gpt-oss 20B MXFP4. Les résultats bruts et évalués sont dans `references/instructions/`. À température 0, trois répétitions donnaient des résultats identiques, mais Qwen3.5 y entrait dans des boucles de réflexion jusqu’à la limite de génération : le banc conserve donc la température de l’application. Gemma 4 12B Q4_K_M fait planter llama-server b13530 (`free(): invalid pointer`) quand la requête contient le `reasoning_content` d’un tour d’outil précédent. Le crash est reproductible sur une requête isolée et disparaît sans ce champ. Les GGUF des essais sont vérifiés par SHA-256 et conservés tant que d’autres étapes en ont besoin. T4 vérifie aussi que la réponse suivant le compactage respecte la consigne de langue donnée au premier message.

## Budget d’outils

`bash tests/memory-chat.sh` exerce le QML et le bridge natif. Le test couvre un lot de 21 appels en Standard, la pause au 20e, la reprise du dernier appel avec son contexte, la conservation de la réponse partielle et du préréglage, le maintien des validations d’écriture et du niveau d’accès réseau, la boucle, la conclusion sans outils, l’annulation et le plafond à 300. `bash tests/discussions.sh` vérifie également la conservation du réglage lorsqu’un client réécrit les messages.

Sur Kaji avec Qwen2.5 1.5B Instruct Q4_K_M et llama.cpp b13530, `SHINKA_BUDGET_TEST_MODEL=/chemin/model.gguf bash tests/memory-chat.sh` a appelé réellement l’outil de lecture sur un dossier de test, suspendu l’analyse après une étape et restitué le code fictif CERULEAN-731 dans la conclusion sans relancer d’outil. Le GGUF de cet essai a été vérifié et supprimé.

## Shikō · Phase 1

Sur Kaji, llama.cpp b13530, principal stories260K sur RX 6700 XT/Vulkan (contexte 512), résident Qwen2.5 0.5B Instruct Q4_K_M sur CPU (2 threads, contexte 1 024, batch 128, KV Q8). Le test traverse le bridge Qt, mesure les deux processus en parallèle et redémarre le principal avec un contexte de 256. Le même PID résident reste prêt. Décharger Shikō laisse le principal prêt.

| Condition | Principal | Shikō |
|---|---:|---:|
| Principal seul | 3 040 tok/s | — |
| Principal actif, Shikō chargé au repos | 2 483 tok/s | — |
| Générations simultanées | 2 527 tok/s | 56,3 tok/s |
| Shikō seul à générer, principal chargé au repos | — | 53,8 tok/s |

Au repos, Shikō occupe 583 Mio de RSS et 0 octet de VRAM observable. Sur l’intervalle d’une seconde, le processus d’inférence n’a accumulé aucun tick CPU. Chargement en 311 ms. Chaque génération principale demande 128 tokens avec les mêmes 11 tokens de prompt en cache. Ces mesures uniques durent environ 42 à 51 ms côté principal ; elles indiquent le coût observé dans ce test, avec une variabilité qui empêche d’isoler une perte reproductible sur des modèles usuels.

Reproduction avec le moteur de test dans `PATH` et ses bibliothèques accessibles : `SHINKA_PRIMARY_TEST_MODEL=/chemin/principal.gguf SHINKA_RESIDENT_TEST_MODEL=/chemin/resident.gguf SHINKA_SHIKO_DEVICE=Vulkan0 bash tests/memory-chat.sh`. Le script utilise le port local 8787 et un espace XDG temporaire. Le GGUF Qwen téléchargé pour cet essai a été vérifié et supprimé ; le modèle de contrôle déjà en cache est conservé.

## Extension de l’autotuner, build llama.cpp 13530

Kaji, essais Quick avec les mêmes limites pour chaque candidat d’un modèle :

| Modèle | Backend / contexte | Génération courte / longue | Prompt | Résultat |
|---|---|---:|---:|---|
| stories260K (contrôle dense) | CPU / 512 | 4 879 / 4 294 tok/s | 73 108 tok/s | Le placement de référence reste en tête après l’essai batch/UBatch. Ces valeurs concernent un micro-modèle de test. |
| Qwen3.6-35B-A3B MTP UD-IQ2_M | Vulkan RX 6700 XT / 1 024 | 48,80 / 50,28 tok/s | 624,99 tok/s | 39 couches GPU, KV f16, spéculation désactivée. Le profil passe le replay de stabilité à 939 tokens de prompt. |

Pour le MoE, la fenêtre allouée est de 1 024, les mesures courtes et longues demandent 128 tokens à température zéro, et le replay indépendant en demande 64. Chargement du gagnant ≈ 8,23 s. Délai médian de première sortie en mesure ≈ 896 ms. Pic RSS ≈ 11,24 Gio, VRAM libre système relevée au minimum ≈ 1,91 Gio. Le premier essai GPU a été arrêté parce que le compteur de placement était masqué dans les journaux. Avec la journalisation de mesure, les placements de référence ont été validés. L’essai MTP a rencontré la limite de l’extrait de journal, et les candidats cache ont été écartés par le filtre de marge VRAM. La vérification du placement a depuis été déplacée avant le décodage et le candidat cache réserve davantage de couches d’experts en RAM. La variante combinée, le taux d’acceptation MTP et les gains du cache restent à confirmer en matériel réel. Le GGUF vérifié et son fragment incomplet ont été supprimés.

Le replay long de 64 tokens a mesuré 27,94 tok/s. Les débits de la table correspondent aux fenêtres de mesure de 128 tokens après chauffe. La suite Rust (35 tests passés, 5 ignorés), Clippy, le contrôle Qt hors écran et le test réel `tests/api.sh` (HTTP, HTTPS et réglages persistés du moteur) passent après les corrections.

## Interface web

Sur Kaji, `node --check ui/browser/app.js` et le test d’intégration Qt avec le GGUF stories déjà disponible ont réussi. Le client de test vérifie les ressources et le QR code, le manifeste et l’icône, le refus des origines et hôtes non admis, les conversations partagées, la lecture de la mémoire, le flux HTTP par fragments, la demande d’interruption et le rechargement du modèle local.

```sh
export PATH="$HOME/.cache/shinka-test/bin:$PATH"
export LD_LIBRARY_PATH="$HOME/.cache/shinka-test/bin"
SHINKA_WEB_TEST_MODEL="$HOME/.cache/shinka-test/stories.gguf" bash tests/memory-chat.sh
```

Le test utilise le port local 8787 réservé au modèle. Il lance le serveur web sur un port temporaire de boucle locale. Il reste à vérifier le rendu sur iPhone et l’ajout à l’écran d’accueil sur un appareil physique.

## Yume

- `cargo build --locked && PYTHONDONTWRITEBYTECODE=1 python3 tests/yume.py` vérifie le stockage et la reprise avec des sorties contrôlées : plusieurs discussions, faux ordre et fausse provenance, hypothèse et décision, doublon, conflit, oubli, curseur et annulation.
- `bash tests/memory-chat.sh` charge les QML et vérifie le fonctionnement de la discussion et de la mémoire 0.14 avec la migration. Ce contrôle ne couvre pas la manipulation visuelle du rapport.
- `PYTHONDONTWRITEBYTECODE=1 python3 tests/yume-live.py` lance llama-server sur la boucle locale et traite deux discussions dans une base isolée. Le GGUF est vérifié puis supprimé. L’essai couvre l’extraction et la validation via le cœur CLI, avec un transport de test indépendant du bridge.

Sur Kaji avec Qwen2.5 1.5B Instruct Q4_K_M, CPU seul, quatre threads et contexte de 4 096 : deux propositions validées, un fait et une préférence. Cycle en 3,89 s après chargement du modèle, 358 tokens d’entrée et 95 de sortie. RSS du serveur après chargement 1 345 092 Kio, pic depuis démarrage 1 397 744 Kio, soit un écart observé d’environ 51 Mio. Aucun offload GPU dans cet essai. La variante 0.5B avec la consigne initiale a retourné deux listes vides. Les mesures ne caractérisent pas la qualité sur des archives de grande taille.

## Mémoire 0.14

`cargo build --locked && python3 tests/memory.py` exerce le vrai binaire dans des répertoires XDG isolés, y compris les conflits, l’oubli, les suggestions, les budgets, la restauration, un SIGKILL en cours d’import et le contrôle d’intégrité SQLite.

`bash tests/memory-chat.sh` charge les QML et le bridge dans deux processus Qt hors écran successifs. Les discussions et SQLite sont réels. Le transport du modèle est remplacé par une capture des messages et des permissions. Le scénario vérifie la mémorisation explicite, le redémarrage, la sélection d’un second profil, le rôle non privilégié d’un souvenir hostile, le mode temporaire et le serveur distant.

Sur Kaji, 100 fiches synthétiques, 50 rappels CLI avec 256 de budget, médiane 3,52 ms et 95e centile 3,74 ms, lancement du binaire debug inclus. Contrôle CPU sur stories260K déjà en cache, même llama.cpp, contexte 512, 96 tokens demandés, trois répétitions par série. Ordre ancien/nouveau/nouveau/ancien : médianes de décodage 6 005 / 6 350 / 6 363 / 6 367 tok/s. Ce contrôle porte sur le chemin benchmark. Le coût de préremplissage des souvenirs à contexte long reste à mesurer.

`python3 tests/memory-live.py` est un essai réseau explicite. Sur Kaji, CPU, contexte 2048, SmolLM2 360M Instruct et Qwen2.5 0.5B Instruct ont reçu séparément la même question après récupération locale depuis une seule base. Les deux ont restitué le code fictif SAPHIR-27. SmolLM2 a repris la phrase complète et Qwen2.5 le code seul. Chaque GGUF Q4_K_M a été vérifié puis supprimé avant le suivant. Cette vérification porte sur un rappel factuel.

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
