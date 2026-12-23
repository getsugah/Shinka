# Historique

## 0.20.0 — 2026-12-23

- Consignes : identité, permissions, méthode et Internet réécrites dans `Instructions.js` ; une lecture seule n'empêche plus de lire ; un refus n'arrête plus le reste de la demande ; descriptions de pagination des outils précisées.
- Contexte : un résultat abrégé garde sa pagination et la quantité retirée ; les messages antérieurs de l'utilisateur et ses contraintes restent quand les tours précédents partent ; réduction stable par paliers pour le cache du moteur.
- Conclusion forcée : liste de tous les appels effectués, un résultat par source avec une place partagée, et une réponse qui distingue vérifié, incertain et non examiné.
- Reprise : après une erreur de génération pendant une analyse, le message suivant reprend la mission avec ses résultats, son budget et ses refus, sans relancer d'outil.
- Compactage : les messages de l'utilisateur antérieurs au résumé restent tels quels, et le résumé commence par ses consignes durables.
- Modes : la même identité (date, langue, données qui ne sont pas des consignes) en mode personnel, sans outils, avec un serveur distant et dans le chat web, qui tient aussi compte du résumé de compactage. Le mode personnel reste sans outils.
- Tests : banc de missions de référence (`tests/missions.py`), trace des compteurs du moteur avec `SHINKA_TRACE`, contrôles de projection, de reprise et de stabilité du préfixe.

## 0.19.1 — 2026-12-22

- Serveur : une réponse en cours peut se terminer après l’échéance de la connexion HTTP réutilisable.
- Discussion Qt : meilleur diagnostic des flux interrompus, retransmission des journaux du moteur et correction de la mise en forme Markdown différée.
- Modèles : téléchargement depuis un lien direct vers un fichier GGUF, avec suivi du transfert, annulation et inscription dans les modèles installés.

## 0.19.0 — 2026-12-22

- Discussion Qt : séparation de la présentation, de la session et des calculs de contexte, avec un contrôle automatisé de la reprise après compactage.
- Pont Qt : séparation du transport d’inférence, des accès aux outils, du web, de la mémoire, de Yume et des ressources de Shikō en unités de compilation dédiées.
- Interface Qt, réglages d’inférence et formats de profils, de discussions et de mémoire conservés.

## 0.18.5 — 2026-12-22

- Lecture de fichiers : chaque ligne porte son numéro, pour des analyses qui citent des lignes exactes.
- Discussions : une modification enregistrée deux fois dans la même milliseconde pouvait rester invisible pour l’interface web.
- Clic droit sur un message ou dans la saisie : copier, copier le message, couper, coller, tout sélectionner.

## 0.18.4 — 2026-12-22

- Réglage : le MTP et la Flash Attention étaient rejetés à tort (« placement GPU non confirmé ») car le contrôle ne lisait que la fin du journal du moteur. Il lit maintenant son début.

## 0.18.3 — 2026-12-22

- Barre de droite élargie à 320 px ; « Budget des outils » devient « Outils ».

## 0.18.2 — 2026-12-22

- Barre de droite élargie à 300 px ; la barre de défilement a sa propre place et ne recouvre plus les valeurs.

## 0.18.1 — 2026-12-22

- Barre de droite : les réglages aux valeurs longues ne débordent plus, la valeur est abrégée.
- Compactage déclenché dès que le contexte est rempli aux trois quarts, pour laisser la place au résumé.

## 0.18.0 — 2026-12-21

- Shikō phase 1 : second moteur résident CPU/RAM, réglages, chargement, test et télémétrie indépendants depuis Avancé.
- Discussion : budgets d’outils par conversation, suspension, reprise, conclusion sans outils et détection de répétitions.

## 0.17.0 — 2026-12-21

- Autotuner : essais de spéculation MTP et n-gram, cache d’experts et options de calcul avancées. Mesures sur serveur privé et réutilisation du modèle chargé entre essais compatibles.
- Rapport comparé au placement de référence, paramètres avancés enregistrés dans le profil et modifiables depuis l’interface.

## 0.16.0

- Interface web intégrée au client, à activer par session. Discussions partagées, lecture de la mémoire, génération en flux et contrôle du modèle local.

## 0.15.0 — 2026-12-21

- Yume : consolidation locale manuelle, reprise par lot, revue des propositions, historique et annulation transactionnelle d’un cycle.

## 0.14.0 — 2026-12-21

- Mémoire personnelle SQLite/FTS5 accessible dans la fenêtre et par la CLI. Rappel local borné, sources, traitement des conflits, oubli, sauvegarde et restauration.
- Discussions temporaires, suggestions de préférences sur activation et consultation des souvenirs utilisés par échange.

## 0.13.0 — 2026-12-20

- Barre de droite : quantification, taille, couches, experts et compatibilité MTP du modèle.
- Réglages du moteur par modèle : MTP, type et emplacement du cache KV, batch, ubatch, cache des discussions, couches sur la carte, experts en mémoire, cache d’experts, threads, Flash Attention. Retour aux valeurs d’origine en un clic.
- Compactage : le début d’une longue discussion devient un résumé au lieu d’être oublié, automatiquement ou à la demande.
- Correction : « Réflexion : sans » était refusé par Qwen4.
- `serve` accepte ces réglages en options ; `/api/status` les indique.

## 0.12.1 — 2026-12-20

- Discussion : messages, demandes d’accord et saisie dans une même colonne centrée, un peu plus large. Les messages restaient collés à gauche dans une grande fenêtre.
- Le texte s’efface en haut et en bas de la conversation au lieu d’être coupé net.

## 0.12.0 — 2026-12-20

- Utilisation : jauges pour la place du modèle sur la carte et en mémoire.
- Répartition des couches entre la carte et le processeur, aussi pour les réglages déjà faits.

## 0.11.0 — 2026-12-20

- Panneau de réglages : place prise par le modèle sur la carte et en mémoire, températures de jonction et de mémoire de la carte.
- Vitesse mesurée sur des réponses de 32 à 256 tokens au lieu de 16 : la vitesse en discussion longue était très sous-estimée. Elle n’est plus affichée pour les anciens réglages.
- Réglage : la place réellement libre sur la carte est mesurée puis utilisée.

## 0.10.0 — 2026-12-20

- Nouvelle interface : barre latérale, discussion aérée, choix du modèle en tête, panneau de réglages.
- Réglages : contexte de 4k à 128k selon le modèle, réflexion sans, courte ou libre, réponses précises, normales ou créatives.
- Vitesse affichée pendant et sous chaque réponse, place occupée dans le contexte.
- Écran de réglage en cours : avancement, meilleure vitesse, mémoire occupée, comparaison.
- Réglage plus court : les répartitions voisines ne sont plus mesurées plusieurs fois, deux remplissages de moins en mode approfondi, cache quantifié retiré (il n’était jamais retenu).
- `serve --context` pour un contexte plus court que celui du réglage. `optimize` accepte jusqu’à 131072.
- Correction : un message envoyé juste après un changement de modèle pouvait être perdu.

## 0.9.0 — 2026-12-20

- Dossier ouvert au modèle, pour chaque discussion : lecture, écriture sur accord ou écriture libre. Modification montrée avant l’accord, copie de l’ancienne version, bouton Annuler. Ni suppression, ni commande, ni sortie du dossier.
- Internet : recherche DuckDuckGo et lecture de pages, avec un interrupteur. Accord demandé pour chaque recherche dès qu’un fichier a été consulté dans la discussion.
- Correction : la carte graphique pouvait être écartée à tort quand le modèle continuait le texte de mesure par des lignes blanches (Gemma 4 E4B : 83 tokens/s au lieu de 12).
- L’API accepte les outils (tools, tool_calls) et les transmet au client sans rien exécuter.

## 0.8.0 — 2026-12-20

Discussions enregistrées automatiquement dans ~/.local/share/shinka/discussions, liste, recherche sans accents ni casse dans les titres et les messages, reprise avec le modèle de son choix, suppression.

## 0.7.0 — 2026-12-20

- Catalogue de huit modèles avec estimation pour la machine (idéal, utilisable mais plus lent, trop gros), choix de la version, téléchargement vérifié et repris après une coupure, suppression.
- Discussion suivie, réponse affichée au fur et à mesure, réflexion repliée, interruption.
- Interface en trois pages : Modèles, Discussion, Avancé. Thème clair ou sombre de Sora.
- Correction : sur un système en français, le moteur écrivait ses mesures avec une virgule et toutes étaient refusées.
- Correction : repli sans Flash Attention quand le pilote graphique plante (Mesa 25.0.7, textes longs), au lieu de retenir le processeur.
- Réglage plus court : un candidat qui ne peut plus gagner est abandonné avant les longs textes.
- Correction : l'ancienne interface restait affichée après une mise à jour (date identique des fichiers QML).

## 0.6.0 — 2026-12-20

Activation des profils et vérification des modèles. Moteur CPU et Vulkan inclus. API texte, contrôle réseau TLS et jeton. Interface Qt6/QML avec Sora UI, démarrage du serveur, conversation et consultation distante. Paquets bureau et headless.

## 0.5.0 — 2026-12-20

GGUF multifichiers, inventaire de tenseurs, recherche de placement MoE et comparaison des caches. Suivi PSI, défauts majeurs et activité du swap. Références Qwen4 de Kaji conservées séparément des réglages de recherche.

## 0.4.0 — 2026-12-20

Première recherche Quick et Deep. Calibrage des remplissages, classement Balanced partiel et profils expérimentaux SQLite.

## 0.3.0 — 2026-12-20

Reprise transactionnelle des benchmarks interrompus, verrou par base, réserves RAM et VRAM, plafond optionnel RLIMIT_AS et diagnostic des échecs mémoire.

## 0.2.0 — 2026-12-20

Benchmarks répétés, mesures système, annulation, historique SQLite et médianes hors chauffe. Écoute réseau configurable inscrite au plan du serveur.

## 0.1.0 — 2026-12-20

Première CLI expérimentale. Diagnostic Linux, métadonnées GGUF, SHA-256, détection de llama-completion et génération isolée. Paquets de développement DEB et RPM.
