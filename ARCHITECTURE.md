# Architecture et compatibilité

Le binaire Rust utilise la cible x86-64 standard. La sélection des instructions de calcul appartient à la distribution de llama.cpp utilisée.

- src/hardware.rs lit procfs, sysfs, DRM et hwmon sans privilèges. Les valeurs absentes restent nulles. Les caches décrivent CPU0. Les compteurs VRAM dépendent du pilote. Les versions Mesa, les domaines powercap et la topologie complète restent à intégrer.
- src/model.rs inspecte les métadonnées GGUF v2/v3 little-endian avec limites de taille. Les descripteurs de tenseurs sont contrôlés, mais la compatibilité des quantifications et le contenu des poids exigent un essai du moteur.
- src/engine.rs encapsule llama-completion. Chaque commande a son propre groupe de processus et des sorties temporaires. Un délai et une surveillance de la taille des sorties limitent les essais. La fin du parent entraîne celle du moteur direct. Un processus séparé facilite les changements de version et isole les plantages. Une bibliothèque donnerait un accès plus précis aux tokens et éviterait les rechargements, au prix d’un couplage ABI et d’un risque de plantage partagé.
- src/main.rs orchestre la CLI. Les mesures, la supervision, SQLite et la sélection sont séparées. L’API et Qt seront des clients du cœur headless.

## Qwen4

Le [registre b13530](https://github.com/ggml-org/llama.cpp/blob/b13530/src/llama-arch.cpp) expose qwen4exp avec [une implémentation spécifique](https://github.com/ggml-org/llama.cpp/blob/b13530/src/models/qwen4exp.cpp). Aucun alias générique qwen4 n’est présumé. Un [incident Vulkan sur gfx1151](https://github.com/ggml-org/llama.cpp/issues/29028) illustre la nécessité de tester le premier décodage. Il ne permet aucune conclusion sur NAVI22 ou sur la version locale.

Sur Kaji, les essais historiques b13530 ont chargé IQ3_XXS et Q4_K_M en mode hybride Vulkan, et IQ3_XXS en CPU. Le parcours Quick a ensuite été validé sur ces deux variantes avec Shinka 0.5.0 (voir TESTING.md). HIP reste à valider. Les contrôles de placement et de décodage dépendent des journaux de b13530.

## Accès réseau

Le serveur Rust expose une liste restreinte de routes HTTP et démarre llama-server sur un socket Unix privé. Le réseau utilise TLS et un jeton Bearer. Les endpoints de gestion sont en lecture seule. La sélection du profil et les imports restent locaux. Les modèles sont contrôlés par empreinte avant utilisation. Voir SERVER.md.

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
- Un refus vaut pour toute la réponse. Vingt étapes au maximum par réponse. Les anciens résultats sont retirés quand ils dépassent la moitié du contexte.

placement::split donne la part des couches posées sur la carte, en poids, à partir du modèle et du réglage enregistrés. Les tables hors des couches, seulement consultées, n’y sont pas comptées : la part diffère donc de la mémoire occupée. Ce n’est pas une part du temps de calcul.
