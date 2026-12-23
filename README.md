# Shinka — 進化

Version 0.20.0 expérimentale. Catalogue de modèles, réglage automatique, discussion, mémoire personnelle avec Yume, CLI, serveur de texte, interface Qt 6 avec Sora UI et accès web local.

## Budget d’outils par discussion

Dans **Discussion → Réglages → Discussion**, choisir **Standard** (20), **Approfondi** (50), **Analyse de projet** (100) ou **Avancé** (200). Le choix reste associé à la discussion. Chaque appel compte pour une étape, y compris si plusieurs appels sont proposés à la fois ou si une opération est refusée.

Au point de contrôle, **Autoriser 20 étapes supplémentaires** reprend le lot en cours avec les mêmes permissions et les résultats déjà obtenus. **Terminer l’analyse** demande une conclusion avec les informations collectées et retire les outils de la requête. À 300 appels ou quand deux séquences identiques produisent les mêmes résultats, la conclusion et l’annulation restent disponibles.

La réponse partielle et le message de suspension restent dans l’historique. La reprise du lot est disponible tant que l’investigation reste ouverte. Quitter la discussion ou fermer Shinka termine la session suspendue. Si la fenêtre de contexte impose de réduire les données envoyées, Shinka garde en mémoire le fil original et transmet des extraits.

## Shikō · Modèle résident

Dans **Avancé → Shikō…**, sélectionner un GGUF local, régler les threads, le contexte, le batch et le format du cache KV, puis choisir **Charger Shikō**. L’encadré **Tester Shikō** envoie un échange indépendant à ce modèle CPU. Le bouton **Décharger Shikō** libère ses ressources. Les paramètres sont mémorisés et le chargement est manuel à chaque session.

Les deux moteurs ont leur propre contexte. Shikō reste chargé quand le modèle principal est remplacé ou arrêté. Les tests de Shikō et les benchmarks de l’autotuner sont mutuellement exclus dans la fenêtre. La section affiche séparément le RSS et la VRAM observables via Linux et les derniers débits affichés par les moteurs.

## Accès web

Dans **Avancé → Interface web…**, choisir une adresse et un port puis activer l’interface pour la session. `127.0.0.1:8799` convient au même ordinateur. Pour un iPhone sur le même réseau, choisir `0.0.0.0`, puis sélectionner l’adresse privée proposée et scanner son QR code. Dans Safari, utiliser **Partager → Sur l’écran d’accueil**. Le raccourci a besoin de joindre Shinka et la fenêtre doit rester ouverte.

Le serveur web utilise HTTP sans authentification. Tout appareil joignant le port depuis le réseau privé a accès aux discussions, à la mémoire et aux commandes proposées par la page. Activer uniquement sur un réseau de confiance et garder ce port hors d’Internet. Le serveur web est désactivé à chaque démarrage. L’adresse et le port sont mémorisés.

Le navigateur reprend les conversations du bureau, consulte la mémoire en lecture seule et charge un modèle déjà réglé. La génération n’utilise ni les outils du bureau ni le rappel de mémoire. Les réglages web prennent les valeurs du bureau au premier chargement et restent propres à l’onglet. Une opération moteur en cours bloque le lancement d’une autre génération ou le changement de modèle. Fermer un onglet peut laisser la réponse se terminer. Utiliser **Interrompre** pour l’arrêter.

## Mémoire personnelle

Dans une discussion locale, saisir « Retenir que Musubi deviendra le panneau de configuration officiel de Sora. ». Ouvrir une nouvelle discussion locale et demander « Quel sera le rôle de Musubi ? ». Le bouton **Consulter** du message « Souvenirs utilisés » ouvre les fiches utilisées dans cet échange. La recherche fonctionne sur les mots du message. Les synonymes peuvent nécessiter une reformulation.

La page **Mémoire** permet d’ajouter, rechercher, filtrer, corriger ou oublier une fiche et d’en régler l’importance. Les catégories sont sémantique, procédurale et épisodique. Les suggestions automatiques sont désactivées au départ. Leur activation propose quelques préférences de présentation exprimées par l’utilisateur, à valider dans la page Mémoire. Deux valeurs actives pour un même sujet passent en conflit. Archiver la version écartée, puis activer celle à garder.

**Discussion temporaire** ouvre un échange dont les messages, rappels et propositions restent hors du stockage persistant. En discussion ordinaire, le rappel est disponible en local lorsque les outils Internet et dossier sont fermés. Une discussion ayant utilisé la mémoire reste réservée au modèle local, outils désactivés. Le budget se règle dans Mémoire, zéro désactive le rappel.

**Exporter** crée un nouveau fichier JSON privé, en clair, avec les fiches et les empreintes des oublis. **Restaurer** le charge dans une mémoire vierge. L’historique des discussions et les préférences de l’interface se sauvegardent séparément. Oublier une fiche la retire du rappel. Les messages déjà écrits restent dans leur discussion, que l’utilisateur peut supprimer séparément.

La commande locale `shinka memory` accepte une requête JSON sur son entrée standard, par exemple `echo '{"op":"list","query":"Musubi"}' | shinka memory`.

### Consolider avec Yume

Ouvrir **Mémoire → Yume…**. Charger le modèle local actif ou choisir un autre modèle réglé, puis lancer la consolidation. Yume utilise le serveur local et garde la discussion active à part. Le modèle sélectionné remplace celui déjà chargé. Prévoir au moins 2 048 tokens de contexte.

Le rapport associe chaque proposition à une citation de l’utilisateur, à sa source et à un niveau de confiance. Vérifier les citations, puis valider ou rejeter chaque proposition. « Remplacer la fiche » rend l’ancienne version obsolète. Une hypothèse validée reste à vérifier. Terminer le cycle après ces décisions. Un cycle terminé peut être annulé depuis l’historique si les fiches concernées sont toujours dans l’état attendu.

Après une interruption, rouvrir Yume et cliquer sur **Reprendre**. Le dernier lot incomplet est soumis de nouveau. Si un modèle renvoie régulièrement des réponses invalides ou vides, choisir un modèle plus capable. La consolidation porte sur les déclarations de l’utilisateur dans les discussions locales enregistrées, y compris les résultats d’expériences qu’il y a consignés. Elle fonctionne sur demande.

## Installation depuis le dépôt Sora

Sur une machine Debian 13 amd64 déjà configurée avec le dépôt signé de Sora, utiliser `sudo apt update` puis `sudo apt install shinka`. Lancer Shinka depuis le menu ou avec `shinka-ui` sans sudo. Pour un serveur sans interface graphique, installer uniquement `shinka-server`. Le moteur llama.cpp b13530 CPU et Vulkan est inclus. Prévoir un pilote Vulkan fonctionnel pour utiliser le GPU.

Dans Modèles, choisissez un modèle du catalogue, collez un lien direct HTTP(S) vers un GGUF complet ou ajoutez un fichier local. Choisissez ensuite Régler, puis Discuter. L’indication affichée est une estimation d’après la taille :

- Idéal : tient dans la carte graphique (mémoire totale moins 1 Gio, puis 10 % de marge) ;
- Utilisable, plus lent : déborde dans la mémoire du PC, ou aucune carte graphique ;
- Trop gros : téléchargement du catalogue désactivé. Un fichier ajouté peut toujours être essayé.

Les téléchargements vont dans ~/.local/share/shinka/models. Ceux du catalogue vérifient l’empreinte SHA-256 attendue et reprennent après une coupure. Pour un lien direct, Shinka vérifie la structure GGUF et calcule une empreinte locale. Le transfert redémarre du début après une interruption. Les GGUF en plusieurs parties peuvent être ajoutés depuis des fichiers locaux. Les fichiers ajoutés restent à leur emplacement et ne sont jamais supprimés par Shinka. Les discussions sont enregistrées dans ~/.local/share/shinka/discussions (un fichier JSON par discussion, non chiffré, lisible par son seul propriétaire). Texte uniquement.

Sous la discussion, un dossier peut être ouvert au modèle : Lecture, Sur accord (chaque modification est montrée avant d’être écrite) ou Écriture libre. Fichiers texte de 1 Mo au maximum ; PDF, images et documents Word ne sont pas lus, les fichiers cachés sont exclus. L’ancienne version d’un fichier modifié est gardée dans ~/.local/share/shinka/sauvegardes, sans nettoyage automatique. À la réouverture d’une discussion, Écriture libre redevient Sur accord.

L’interrupteur Internet autorise la recherche avec DuckDuckGo et la lecture des pages trouvées. Les mots cherchés sont envoyés à DuckDuckGo et les pages visitées voient l’adresse IP ; la discussion reste sur le PC. Ces outils sont désactivés avec un serveur distant. Le serveur lancé par la fenêtre s’arrête à sa fermeture.

Le moteur doit connaître l’architecture du modèle : un modèle plus récent que llama.cpp b13530 peut demander une mise à jour du moteur.

## Utilisation sans bureau

```sh
shinka models catalog
shinka models download gemma-4-12b
shinka models download-url 'https://exemple.net/modele.gguf' --progress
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

Utiliser uniquement des moteurs, des liens et des fichiers de confiance. Le prompt est visible dans les arguments du processus. Hors optimisation, generate et benchmark demandent jusqu’à 99 couches sur GPU. Pour les gros modèles, préférer optimize. Se limiter aux petits modèles adaptés à la mémoire disponible. Les commandes `models download` et `models download-url` téléchargent uniquement à la demande.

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
