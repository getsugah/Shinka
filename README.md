# Shinka — 進化

Version 0.12.0 expérimentale. Catalogue de modèles, réglage automatique, discussion, CLI, serveur de texte et interface Qt 6 avec Sora UI.

## Installation depuis le dépôt Sora

Sur une machine Debian 13 amd64 déjà configurée avec le dépôt signé de Sora, utiliser `sudo apt update` puis `sudo apt install shinka`. Lancer Shinka depuis le menu ou avec `shinka-ui` sans sudo. Pour un serveur sans interface graphique, installer uniquement `shinka-server`. Le moteur llama.cpp b13530 CPU et Vulkan est inclus. Prévoir un pilote Vulkan fonctionnel pour utiliser le GPU.

Page Modèles : télécharger un modèle proposé ou ajouter n’importe quel fichier GGUF, choisir Régler, puis Discuter. L’indication affichée est une estimation d’après la taille :

- Idéal : tient dans la carte graphique (mémoire totale moins 1 Gio, puis 10 % de marge) ;
- Utilisable, plus lent : déborde dans la mémoire du PC, ou aucune carte graphique ;
- Trop gros : téléchargement du catalogue désactivé. Un fichier ajouté peut toujours être essayé.

Les téléchargements vont dans ~/.local/share/shinka/models, sont vérifiés par SHA-256 et reprennent après une coupure. Les fichiers ajoutés restent à leur emplacement et ne sont jamais supprimés par Shinka. Les discussions sont enregistrées dans ~/.local/share/shinka/discussions (un fichier JSON par discussion, non chiffré, lisible par son seul propriétaire). Texte uniquement.

Sous la discussion, un dossier peut être ouvert au modèle : Lecture, Sur accord (chaque modification est montrée avant d’être écrite) ou Écriture libre. Fichiers texte de 1 Mo au maximum ; PDF, images et documents Word ne sont pas lus, les fichiers cachés sont exclus. L’ancienne version d’un fichier modifié est gardée dans ~/.local/share/shinka/sauvegardes, sans nettoyage automatique. À la réouverture d’une discussion, Écriture libre redevient Sur accord.

L’interrupteur Internet autorise la recherche avec DuckDuckGo et la lecture des pages trouvées. Les mots cherchés sont envoyés à DuckDuckGo et les pages visitées voient l’adresse IP ; la discussion reste sur le PC. Ces outils sont désactivés avec un serveur distant. Le serveur lancé par la fenêtre s’arrête à sa fermeture.

Le moteur doit connaître l’architecture du modèle : un modèle plus récent que llama.cpp b13530 peut demander une mise à jour du moteur.

## Utilisation sans bureau

```sh
shinka models catalog
shinka models download gemma-4-12b
shinka models list
shinka models remove 1
shinka models import /chemin/modele.gguf
shinka optimize --model /chemin/modele.gguf --context 16384 --budget-seconds 7200
shinka profiles list
shinka profiles activate 1
shinka run --prompt "Bonjour" --tokens 64
shinka serve
```

Remplacer 1 par l’identifiant retourné. L’import enregistre le chemin, sans copier les poids. Utiliser `shinka status` pour identifier le profil actif. `run` effectue une complétion brute. Pour la conversation, consulter SERVER.md dans /usr/share/doc/shinka-server/.

## Compilation locale



Prévoir une chaîne Rust récente (version testée 1.100.1, minimum 1.89) pour le verrouillage de fichier. Vérifier rustc --version après installation des prérequis Debian 13
```sh
sudo apt install cargo rustc build-essential cmake
cargo build --locked --release
target/release/shinka hardware
target/release/shinka inspect /chemin/modele.gguf
target/release/shinka engine
target/release/shinka generate --model /chemin/modele.gguf --device cpu --prompt Once
```

Les deux dernières commandes demandent llama-completion dans le PATH ou --engine /chemin/llama-completion. Pour Vulkan, remplacer cpu par l’identifiant exact donné par engine. Sortie JSON. Voir TESTING.md pour le moteur déjà disponible sur Kaji.

Utiliser uniquement des moteurs et fichiers locaux de confiance. Le prompt est visible dans les arguments du processus. Hors optimisation, generate et benchmark demandent jusqu’à 99 couches sur GPU. Pour les gros modèles, préférer optimize. Se limiter aux petits modèles adaptés à la mémoire disponible. Aucun service ni téléchargement automatique : le réseau sert uniquement à `models download`, à la demande.

Actualiser le catalogue : `./catalogue/generer.py`, relire la différence, puis essayer au moins un nouveau modèle.

Voir ARCHITECTURE.md, OPTIMIZER.md, ROADMAP.md, PACKAGING.md, TESTING.md et CHANGELOG.md.

## Benchmarks locaux

```sh
target/release/shinka benchmark --model /chemin/modele.gguf --device cpu --context 512 --tokens 32 --repeats 3 --timeout 120
target/release/shinka history
target/release/shinka history 1
```

Chaque commande benchmark lance une chauffe puis les répétitions demandées dans des processus distincts. Le délai s’applique à chaque processus. Ctrl+C annule la mesure en cours. Les vingt dernières sessions sont visibles avec history. Un identifiant donne les détails. SQLite conserve les chemins locaux, empreintes, paramètres, informations matérielles, mesures et erreurs dans $XDG_DATA_HOME/shinka/benchmarks.sqlite3 ou ~/.local/share/shinka/benchmarks.sqlite3.

Le contexte indique la capacité allouée. Le texte de test est court et fixe. Ces résultats ne permettent pas de choisir un profil à contexte long.

## Serveur

Écoute par défaut sur 127.0.0.1:8787. Toute écoute réseau, y compris --bind 0.0.0.0, exige un certificat TLS, sa clé et un jeton. Voir SERVER.md.

## Reprise et mémoire des benchmarks

Répéter la commande initiale en ajoutant `--resume ID`, où ID est le numéro indiqué par `history`. Une nouvelle session effectue sa propre chauffe et réutilise les répétitions réussies. Le champ `reused` indique combien. Un changement de contexte, modèle, matériel détecté, version du moteur ou paramètres mesurés bloque la reprise. Le délai par processus peut changer. Les sessions antérieures à la version 0.3 restent consultables sans reprise.

- `--reserve-ram-mib 1024` fixe le seuil par défaut sur MemAvailable.
- `--drm-card 0 --reserve-vram-mib 1024` protège la réserve estimée sur /sys/class/drm/card0 si les compteurs existent. Vérifier la correspondance avec le GPU choisi. L’indice Vulkan et le numéro DRM peuvent différer.
- `--max-as-mib 8192` est un exemple de plafond facultatif pour l’espace virtuel du processus, y compris les bibliothèques et fichiers mappés. Une valeur trop basse peut empêcher le chargement du pilote.

Les limites mémoire concernent benchmark et optimize. Les réserves sont surveillées par sondage et ne garantissent pas la prévention d’un pic entre deux lectures.

## Optimisation expérimentale

Installer ou rendre accessibles les exécutables compatibles llama-completion et llama-tokenize dans le même dossier. Avec --engine, le second exécutable est recherché à côté du premier. Voir TESTING.md pour le cache de test sur Kaji.

```sh
target/release/shinka optimize --model /chemin/modele.gguf --context 512 --depth quick
target/release/shinka optimize --model /chemin/modele.gguf --context 16384 --depth deep --objective balanced --budget-seconds 5400
target/release/shinka profiles list
target/release/shinka profiles show 1
target/release/shinka history 1
```

Remplacer 1 par l’identifiant retourné. Par défaut, Quick, 16 384 tokens et sélection automatique des périphériques. Utiliser --device cpu ou --device Vulkan0 pour limiter les essais. Adapter le contexte à la capacité du modèle. La recherche démarre uniquement sur demande. Le profil actif est appliqué par run et serve. La commande generate garde ses paramètres explicites.

Balanced utilise les trois mesures de débit disponibles. Consulter OPTIMIZER.md avant d’interpréter un gagnant. Le modèle de contrôle stories260K.gguf est limité à 2048 tokens.

## Modèles MoE et GGUF multifichiers

Indiquer un fragment au format nom-00001-of-00002.gguf. Conserver tous les fragments dans le même répertoire. Shinka retrouve le premier, contrôle la série sans la fusionner et identifie chaque fichier par SHA-256 lors de l’inspection ou de l’optimisation.

```sh
target/release/shinka inspect "$MODELE"
target/release/shinka optimize --model "$MODELE" --depth deep --context 16384 --budget-seconds 7200
```

Le budget est un plafond. Sur un grand modèle, la recherche peut expirer avant sa validation. Le détail reste consultable par history. Le résultat indique les remplissages réels, la répartition des experts, les caches testés et les compteurs d’activité mémoire. Les références Kaji se trouvent dans [references/kaji-qwen4.json](references/kaji-qwen4.json). Le gain éventuel par rapport à ces mesures est calculé dans une exécution distincte à 1024 tokens.
