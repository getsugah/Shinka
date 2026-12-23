# Architecture et compatibilité

## Frontières du client Qt

En 0.18.5, `main.cpp` regroupait l’amorçage Qt et toute la classe `Bridge`, tandis que `ChatPage.qml` contenait les composants visuels, le contexte et l’orchestration de la discussion. Le découpage a été effectué en deux étapes vérifiables. La session et les calculs de contexte ont d’abord été déplacés derrière les interactions existantes. L’adaptateur natif a ensuite été compilé séparément, avec son interface Qt conservée.

| Composant | Responsabilité |
|---|---|
| `ui/main.cpp`, `ChatPage.qml` | Démarrage de l’application Qt, chargement de Sora UI, interactions et présentation de la discussion. |
| `Instructions.js` | Consignes envoyées au modèle : identité, commune à tous les modes et au chat web ; permissions du dossier, méthode et Internet avec les outils ; conclusion forcée, refus et demande de résumé. Elles décrivent les droits sans les accorder. |
| `ChatSession.qml`, `ChatContext.js`, `ToolBudget.js` | État de la discussion, orchestration de la génération et du compactage, projection du contexte, suspension et reprise des outils. La session transmet les demandes de présentation à la vue par signaux. |
| `bridge.h`, `bridge.cpp`, `bridge_engine.cpp` | Façade Qt, configuration et liaison au magasin de discussions, transport d’inférence principal partagé entre le bureau et le web. |
| `tool_access.h`, `bridge_tools.cpp`, `files.h`, `web.h` | Autorisations de la discussion, demandes d’accord et opérations de fichiers et de réseau. Le budget reste dans la session et chaque opération reste soumise à ces contrôles. |
| `bridge_memory.cpp` | Appels locaux au cœur mémoire Rust et à l’inférence Yume. |
| `bridge_resources.cpp`, `resident_ui.h` | Mesures du système et suivi distinct du principal et du résident Shikō. |
| `bridge_web.cpp`, `localweb.h`, `browser/` | Écoute web Qt, opérations autorisées du navigateur et adaptation du flux d’inférence. |

Qt appelle le binaire Rust en sous-processus pour le catalogue, les profils, l’autotuner, la mémoire et le service d’inférence. Le serveur Rust supervise llama.cpp sur un socket Unix privé. Le résident est supervisé séparément. Le stockage des discussions existant est partagé par Qt et le web. La séparation ne crée aucun nouveau format de données, service, protocole ou lien FFI.

Les prochaines extractions pourront isoler le cycle de vie du principal du routage de son flux, puis identifier les opérations de discussion réellement communes au web, à Qt et à la CLI. Les autorisations ont déjà un point d’entrée natif distinct du budget de la session. Ces frontières donnent à Mamori un futur point de raccordement et laissent les intégrations de Shikō et de Yume indépendantes. Les extensions aux agents, à la perception Linux et à l’orchestration des ressources restent distinctes de ce découpage.

## Mémoire personnelle (0.14)

La session Qt conserve le contexte immédiat et le résumé. Discussions conserve les épisodes dans les JSON historiques. Les fiches validées et les procédures vivent dans `$XDG_DATA_HOME/shinka/memory/personal.sqlite3` (par défaut sous ~/.local/share). Le schéma versionné et l’index FTS5 évoluent dans la même transaction. Le module Rust recall réutilise rusqlite embarqué. Aucun identifiant de modèle dans les clés. La fenêtre appelle la CLI adjacente par entrée standard, avec un délai de trois secondes. Les API HTTP et les outils du modèle ne publient aucune commande de mémoire.

Pour le rappel, FTS5 sélectionne les mots significatifs, puis combine BM25, importance, confiance et fraîcheur. Une fiche active seulement peut être rappelée. Le budget par défaut est 256, plafonné à un huitième du contexte et à la place disponible avant génération. La fenêtre réserve les séparateurs et la consigne fixe et majore le coût du texte par ses octets UTF-8. C’est une estimation conservatrice, dépendante du tokenizer et du gabarit pour le décompte exact. Au plus six fiches par tour. La recherche lexicale fonctionne en CPU. Les embeddings et la détection libre de contradictions restent à étudier.

La provenance relie une fiche à un message ou à une saisie manuelle. Le sujet explicite ou déduit de formes françaises simples regroupe les fiches à comparer. Une hypothèse automatique est conservée à vérifier. Les conflits retirent les deux versions du rappel. Les empreintes de contenu normalisé et de source oubliée filtrent les suggestions ultérieures. Les empreintes ne fournissent pas de chiffrement.

Le modèle reçoit le texte rappelé au rôle utilisateur. La politique de la fenêtre et l’autorisation des outils restent dans le code. Une réponse proposant un outil alors que le client les a désactivés est ignorée par le transport. Le journal de conversation garde les identifiants utilisés. La consultation résout ces identifiants à la demande et respecte les oublis ultérieurs.

### Yume

Le schéma SQLite 2 ajoute les cycles, leur file d’événements, les lots en attente et les propositions. Le premier cycle indexe les discussions historiques. Ensuite, le client signale les sauvegardes locales dans `events`, indépendamment du réglage des préférences automatiques. Yume prend une borne de journal, regroupe les événements par discussion et écarte les passages déjà traités par empreinte de source et de contenu. Les discussions temporaires restent hors de l’historique. La sauvegarde JSON et la notification SQLite sont distinctes. Un arrêt exactement entre ces deux écritures peut retarder le traitement jusqu’à une nouvelle sauvegarde de la discussion.

Le bridge utilise un client HTTP sans proxy sur la boucle locale vers le serveur démarré par la fenêtre. Chaque requête transporte une consigne fixe et un lot de citations, avec une enveloppe conservatrice en octets UTF-8 et jusqu’à 640 tokens de sortie. Le client valide la structure, les longueurs, le rattachement de la citation au passage et les types admis. Il ne propose aucun outil. Pour limiter les attributions erronées, seuls les messages utilisateur sont analysés et une décision requiert une formulation explicite reconnue. La qualité de l’extraction dépend du modèle et la confiance est indicative.

Le rapport compare les doublons normalisés et les sujets communs. Un marqueur explicite de correction distingue une actualisation d’une contradiction potentielle. Les paraphrases et les conflits entre sujets mal alignés peuvent échapper à la détection. Le lot et ses propositions sont validés atomiquement. Le nonce empêche de valider deux fois le même lot. Chaque application vérifie de nouveau le témoin d’oubli, la provenance et la version de la fiche remplacée. Le point de reprise avance après revue complète. L’annulation utilise le journal inverse et refuse toute modification concurrente incompatible, ou tout oubli intervenu depuis. Elle garde le point de reprise. Les exports mémoire 0.14 sauvegardent les fiches et oublis, le suivi des cycles reste dans la base locale.

Le binaire Rust utilise la cible x86-64 standard. La sélection des instructions de calcul appartient à la distribution de llama.cpp utilisée.

- src/hardware.rs lit procfs, sysfs, DRM et hwmon sans privilèges. Les valeurs absentes restent nulles. Les caches décrivent CPU0. Les compteurs VRAM dépendent du pilote. Les versions Mesa, les domaines powercap et la topologie complète restent à intégrer.
- src/model.rs inspecte les métadonnées GGUF v2/v3 little-endian avec limites de taille. Les descripteurs de tenseurs sont contrôlés, mais la compatibilité des quantifications et le contenu des poids exigent un essai du moteur.
- src/engine.rs encapsule llama-completion. Chaque commande a son propre groupe de processus et des sorties temporaires. Un délai et une surveillance de la taille des sorties limitent les essais. La fin du parent entraîne celle du moteur direct. Un processus séparé facilite les changements de version et isole les plantages. Une bibliothèque donnerait un accès plus précis aux tokens et éviterait les rechargements, au prix d’un couplage ABI et d’un risque de plantage partagé.
- src/main.rs orchestre la CLI. Les mesures, la supervision, SQLite et la sélection sont séparées. L’API Rust et le client Qt exploitent ce cœur headless.

## Qwen4

Le [registre b13530](https://github.com/ggml-org/llama.cpp/blob/b13530/src/llama-arch.cpp) expose qwen4exp avec [une implémentation spécifique](https://github.com/ggml-org/llama.cpp/blob/b13530/src/models/qwen4exp.cpp). Aucun alias générique qwen4 n’est présumé. Un [incident Vulkan sur gfx1151](https://github.com/ggml-org/llama.cpp/issues/29028) illustre la nécessité de tester le premier décodage. Il ne permet aucune conclusion sur NAVI22 ou sur la version locale.

Sur Kaji, les essais historiques b13530 ont chargé IQ3_XXS et Q4_K_M en mode hybride Vulkan, et IQ3_XXS en CPU. Le parcours Quick a ensuite été validé sur ces deux variantes avec Shinka 0.5.0 (voir TESTING.md). HIP reste à valider. Les contrôles de placement et de décodage dépendent des journaux de b13530.

## Accès réseau

Le serveur Rust expose une liste restreinte de routes HTTP et démarre llama-server sur un socket Unix privé. Le réseau utilise TLS et un jeton Bearer. Les endpoints de gestion sont en lecture seule. La sélection du profil et les imports restent locaux. Les modèles sont contrôlés par empreinte avant utilisation. Voir SERVER.md.

L’accès web est une écoute distincte dans le client Qt. Qt HTTP Server sert des ressources compilées dans le binaire et des routes métier étroites. Les adresses de transport, l’en-tête Host et l’origine sont contrôlés, et les appels métier exigent un en-tête de requête dédié. Ces vérifications cloisonnent le navigateur. Les appareils du réseau privé autorisé accèdent aux routes sans authentification.

Le bridge confie la génération web à son transport local existant, transforme le flux de llama.cpp en NDJSON et écrit dans le magasin Discussions commun. Au plus une opération interactive possède le transport. Le navigateur demande le chargement à la fenêtre et n’accède qu’aux profils réglés. L’écoute web a la durée de vie du client graphique. Le Markdown est composé avec des nœuds texte et des éléments autorisés. L’icône et le manifeste soutiennent l’ajout à l’écran d’accueil, et le QR est encodé localement.

## Shikō

La fenêtre démarre `shinka resident` dans un second QProcess. Le lanceur réutilise le superviseur de llama-server et parle avec Qt sur un socket Unix placé dans un répertoire privé. Il force le CPU, garde le cache KV en RAM, désactive l’offload et masque les périphériques des backends GPU. L’instance reste disponible sans générer entre les demandes et suit le cycle de vie de la fenêtre. Elle ne participe ni au verrou du moteur principal ni aux routes web, à Yume et à la mémoire.

Le résident vérifie la fenêtre du GGUF, les threads et le batch. Il estime les poids, les buffers et un cache KV F16 puis contrôle la réserve RAM avant chargement et pendant l’initialisation. Le principal vérifie également sa réserve RAM et, si elle est renseignée, la marge VRAM détectée. Ces estimations servent de filtre avant le démarrage et le moteur reste responsable des allocations réelles. L’échec d’une instance remonte sans arrêter l’autre.

## Mesures de phase 2

benchmark.rs utilise les compteurs common_perf_print de llama-completion. Les débits correspondent aux tokens du prompt et aux opérations de décodage divisés par les durées respectives. Un compteur absent ou invalide rend l’essai inutilisable. La médiane exclut la chauffe. Chaque processus recharge le modèle, donc la chauffe ne conserve pas le contexte du moteur.

monitor.rs échantillonne le maximum RSS du processus, la VRAM globale par carte, la pression mémoire et les capteurs accessibles. Intervalle cible de 100 ms puis 1 s après 100 échantillons. Une mesure courte peut manquer les pics. first_output_ms est la première sortie observée par sondage à 25 ms, démarrage inclus. Le tampon de sortie empêche de l’assimiler à un TTFT exact. La puissance instantanée ne mesure pas l’énergie consommée.

storage.rs enregistre chaque répétition séparément. Les tables runs et trials relient configuration et résultats JSON par identifiant. Un arrêt brutal peut laisser une session running.

## Interruptions et mémoire

Un verrou de fichier exclusif par base empêche les benchmarks concurrents. La lecture reste possible. Une reprise explicite accepte cancelled ou running après libération du verrou. Une transaction crée la session liée par resumed_from, copie les mesures réussies hors chauffe et marque interrupted une ancienne session running. Le contrôle compare les identifiants matériels disponibles et ignore les variations de charge et de mémoire libre. Les versions Mesa ne sont pas encore couvertes.

Le processus expérimental hérite des limites système. RLIMIT_AS peut les resserrer. Shinka vérifie la réserve avant le lancement et pendant la boucle de supervision, toutes les 25 ms environ. Un SIGKILL accompagné d’une hausse de oom_kill dans le cgroup partagé suggère un OOM sans établir sa cause avec certitude. Les messages explicites de manque de mémoire GPU, d’allocation et de mappage sont distingués. Un SIGKILL seul reste sans attribution.

## Optimisation

optimizer.rs pilote les candidats, le calibrage et la sélection. engine.rs lance le tokenizer et le moteur avec les limites de monitor.rs. benchmark.rs fournit les compteurs et médianes. Les recherches occupent des sessions SQLite marquées optimization. Les commandes profiles exposent uniquement les sessions terminées avec succès. L’identifiant du profil donne accès aux essais dans history.

## Fragments et tenseurs

Pour chaque fragment, vérifier la numérotation sur disque et dans split.no, split.count et split.tensors.count. Contrôler version, unicité des noms et offsets alignés. Les métadonnées principales viennent du premier fragment. Une empreinte multifichier est le SHA-256 de la concaténation ordonnée des empreintes binaires SHA-256. Un modèle simple garde son empreinte originale. La cohérence structurelle ne prouve pas la provenance des fragments.

Les intervalles entre offsets donnent des tailles incluant le remplissage. layer_bytes associe chaque bloc à deux tailles, poids ordinaires puis experts identifiés par _exps. ou .experts. Les tenseurs globaux hors sortie, les formats convertis au chargement, le cache et les buffers empêchent de déduire une occupation exacte. Les experts partagés restent dans les poids ordinaires.

## Observabilité

Les deltas pswpin, pswpout et pgmajfault de /proc/vmstat concernent toute la machine. Les deux premiers comptent des pages. La PSI mémoire mesure les temps cumulés de blocage en microsecondes. Le champ 12 de /proc/PID/stat donne les défauts majeurs du processus observés avant sa récupération. Une page de fichier mappé peut causer un défaut majeur sans swap. Des valeurs absentes restent nulles. Les comparaisons entre répétitions avec et sans activité de swap exigent la même configuration et le même remplissage. Ce sont des associations, sensibles aux autres activités système.

## Catalogue et interface (0.7.0)

catalogue/catalogue.json est inclus dans le binaire : dépôt, révision figée, tailles et SHA-256. src/catalog.rs choisit la plus grande version qui tient dans la carte, à défaut la plus petite, et télécharge avec curl en HTTPS. La mémoire vidéo est celle annoncée par le moteur : une carte sans pilote utilisable ne compte pas. L’estimation ignore le contexte et les autres applications ; le réglage, lui, mesure la mémoire réellement libre.

ui/Main.qml garde l’état commun, une page par fichier. TunePage.qml n’affiche que des valeurs mesurées. ui/discussions.h enregistre chaque discussion dans un fichier JSON, à l’envoi d’un message et à la fin de la réponse, et fait la recherche. La réflexion est enregistrée mais exclue de la recherche. La discussion ouverte est envoyée entière à chaque message et raccourcie par le début quand elle dépasse la moitié du contexte. Les réponses sont affichées en Markdown ; le moteur QML n’a aucun accès réseau, pour qu’une réponse ne puisse pas charger d’image distante.

## Outils du modèle (0.9.0)

Les outils sont exécutés par la fenêtre, jamais par le serveur. Les limites sont dans le code, pas dans la consigne envoyée au modèle.

- ui/files.h : chemins ouverts avec openat2 (RESOLVE_BENEATH, sans lien symbolique) à partir du dossier choisi. Écriture par fichier temporaire puis renommage, après vérification que le fichier est celui qui a été montré. Dossier personnel entier, racine et dossiers cachés refusés.
- ui/web.h : lecture seule, sans cookie. read_page n’ouvre qu’une adresse venue d’une recherche ou d’un message de l’utilisateur. Adresses locales refusées à chaque redirection. Limite connue : le nom est résolu une seconde fois par Qt au moment de la connexion.
- Fichiers et Internet ensemble : après un accès aux fichiers, chaque recherche demande un accord, pour qu’une page ou un fichier piégé ne puisse pas faire sortir de données sans être vu.
- Un refus vaut pour toute la réponse. Le client compte chaque appel avant de le lancer. Le budget propre à la discussion est enregistré dans son JSON. Une suspension conserve en mémoire la file, les appels appariés et leurs résultats. Une erreur de génération pendant une analyse conserve aussi le fil en mémoire : le message suivant reprend la mission avec les résultats obtenus, le budget et les refus, sans relancer d’outil. Un arrêt volontaire ou un changement de dossier ou de discussion l’abandonne, et ce fil n’est pas enregistré sur disque. Le plafond de 300 reste valable après prolongation. Deux séquences courtes d’appels et résultats identiques suivies du début d’une troisième suspendent le flux. La conclusion envoie une transcription de texte avec les outils désactivés.
- Le client conserve le fil de travail original et réduit la copie envoyée selon la place disponible. Les anciens lots sont tronqués ou retirés en bloc pour préserver l’appariement appel/résultat. Après un compactage, les messages de l’utilisateur antérieurs au résumé sont repris tels quels devant lui, dans la limite d’un quart du contexte : ses consignes durables ne dépendent pas de la qualité du résumé. La réduction est mémorisée pour la mission, ne revient jamais en arrière et descend par paliers à 70 % de la place, pour que le début de la requête reste identique pendant plusieurs tours et que le cache du moteur serve. Elle part de la demande d’origine, y compris après une reprise. Un résultat abrégé garde son début, la quantité retirée et son indication de pagination. Quand les tours précédents doivent partir, les messages de l’utilisateur restent, abrégés au besoin, devant la demande en cours. La conclusion sans outils reçoit la date, la langue, la liste des appels effectués et une seule fois chaque résultat, la place étant partagée entre les sources.

placement::split donne la part des couches posées sur la carte, en poids, à partir du modèle et du réglage enregistrés. Les tables hors des couches, seulement consultées, n’y sont pas comptées : la part diffère donc de la mémoire occupée. Ce n’est pas une part du temps de calcul.
