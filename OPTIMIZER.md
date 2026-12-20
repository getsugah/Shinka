# Optimiseur expérimental

## Version 0.11.0

Les premiers tokens d’une réponse sont plus lents : 16 tokens donnaient 25 tokens/s là où 256 en donnent 41 (Qwen4 35B, RX 7800 XT). Criblage : 128 tokens. Préparation et vérification : 64. Mesures : environ six secondes, entre 32 et 256 tokens, dans la limite du contexte. Les débits des versions précédentes ne sont pas comparables ; `sustained` marque les nouveaux.

L’estimation initiale de la place (VRAM libre moins la réserve, moins 10 %) reste prudente. Après le criblage, Layout::grow part de la mémoire relevée pendant un essai et ajoute des experts ou des couches en gardant la réserve plus 512 Mio. Deux répartitions sont agrandies : la plus rapide, et la plus rapide ayant toutes ses couches sur la carte avec des experts en mémoire. Un modèle dense partagé entre carte et processeur est agrandi de la même façon. Une répartition déjà mesurée est jugée sur sa consommation réelle, plus sur l’estimation.

## Version 0.10.0

Après le criblage, un seul finaliste est gardé par groupe de répartitions voisines (écart d’un dixième des couches au plus) ; un second n’est mesuré que s’il est différent et à moins de 10 % du premier. Les autres servent de réserve si le finaliste échoue en contexte long. Le criblage s’arrête à deux couches près : en dessous, les écarts relevés sur une RX 7800 XT avec Qwen4 35B (moins de 4 %) sont du bruit. Remplissages : 512 et 15018 tokens en rapide, 4096 en plus en approfondi. Au-delà de 16384, tout le contexte est alloué mais le remplissage mesuré reste de 15018 : la vitesse d’un contexte de 128k entièrement rempli n’est pas mesurée.

--progress émet aussi le résultat de chaque essai et une estimation du nombre total d’essais.

## Version 0.7.0

Les candidats GPU passent en premier. Après sa chauffe, un candidat est abandonné si un autre le dépasse partout et si son score ne peut plus atteindre 0,6 fois celui-ci (la génération n’accélère pas quand le contexte se remplit). Un candidat GPU en échec est repris avec --flash-attn off ; le champ flash_attention du profil est appliqué par run et serve. Le moteur est lancé avec LC_ALL=C.UTF-8, ses mesures étant lues dans son journal.

## Version 0.5.0

Pour un MoE, placement.rs estime les poids des derniers blocs à transférer et de la sortie. Avant les essais GPU, Shinka interroge --list-devices. Si une carte DRM est fournie, elle doit correspondre au périphérique choisi. La plus faible disponibilité entre les deux sources est retenue. La réserve par défaut est de 1024 Mio, puis 10 % du reste sont laissés aux allocations supplémentaires. Le montant reste une estimation. Un périphérique sans information de mémoire libre est écarté de la recherche.

Shinka essaie le placement maximal estimé et un placement intermédiaire. Si --n-cpu-moe existe, il essaie de conserver sur CPU les experts des premiers blocs, indépendamment du placement de leurs autres poids. cpu_expert_prefix compte ces blocs. Quick explore un voisinage. Deep réduit le pas jusqu’à une couche. La présélection courte peut manquer un candidat meilleur en contexte long. Les deux ou trois premiers passent aux mesures complètes, ainsi que la paire comparable de caches FP16 si elle a réussi. Le meilleur est rejoué au remplissage maximal. Aucun optimum global n’est garanti.

Le cache KV FP16 suit les couches ou reste en RAM. Un cache K q8_0 avec V FP16 est essayé sur le prompt court si le moteur le propose et si la dimension K est multiple de 32. Cette variante est exclue des gagnants en attendant une validation de qualité. L’activité du swap ne déclenche aucune pénalité automatique. Les débits mesurés participent au classement. Une réserve insuffisante reste éliminatoire.

Les modèles denses gardent leur exploration des threads avec raffinement en Deep. Pour les MoE, la priorité est donnée au placement avec un nombre de threads issu du matériel disponible.

Le prompt anglais reproductible est répété et calibré par llama-tokenize à trois tokens près. La mesure exige le même compte dans llama-completion et 15 évaluations de décodage pour 16 tokens demandés. Le banc force la longueur avec --ignore-eos et désactive le déplacement de contexte. Quick mesure deux remplissages, Deep trois à six avec deux répétitions par niveau. Les processus sont distincts. La chauffe et le contrôle final sont exclus des médianes.

Pour chaque candidat valide, diviser chaque débit par le maximum observé sur les candidats valides. Combiner le décodage court, le décodage au remplissage maximal et la médiane des débits de prompt selon les poids 30/65, 25/65 et 10/65. Qualité, efficacité énergétique et marge mémoire comparative restent absentes. Le score est relatif à une session. Un seul candidat valide obtient mécaniquement 1.

Une erreur de génération, de placement ou de mesure élimine le candidat. Une nouvelle génération au remplissage maximal confirme le premier candidat. En cas d’échec, recalculer les maxima sans lui. Ces contrôles ne prouvent ni la justesse sémantique ni la stabilité prolongée.

Budget de recherche après inspection et détection de 300 secondes en Quick et 5400 en Deep, avec 1800 secondes maximum par processus. Une interruption ou un budget épuisé conserve les essais sans publier de profil. La reprise de benchmark ne concerne pas encore optimize.

## Référence Qwen4 de Kaji

Les valeurs de 11,73 et 11,46 tokens/s sont des observations uniques en contexte 1024. Elles ne servent jamais à générer les candidats. Si toutes les empreintes des fragments correspondent, un essai final reprend le prompt, le contexte et la limite de génération du fichier de référence avec les paramètres découverts. Les 55 tokens de prompt et les trois champs JSON finaux doivent correspondre. Le raisonnement peut précéder le JSON. La sortie brute historique ne respectait donc pas strictement le format demandé. Le test ne démontre ni l’équivalence générale de qualité ni la stabilité à long terme.

Les mesures de débit à 16 384 tokens utilisent une fenêtre de cette capacité avec une marge de génération. Le prompt Qwen4 ouvre explicitement la réflexion. L’adaptateur demande --reasoning on, sans désactiver la réflexion. Le test de débit produit un segment fixe de 16 tokens, distinct de la réponse complète du contrôle de référence. Un écart à la référence sur un autre matériel ou moteur ne peut être attribué à Shinka seul.

## Évolutions prévues

Référence Deep, Balanced, contexte 16 384, budget configurable de 60 à 120 minutes. Quick limitera les candidats. Exhaustive permettra une recherche étendue avec reprise SQLite.

1. Qualifier chaque couple moteur et modèle. Exclure les erreurs, OOM, plantages, sorties corrompues et dépassements de la réserve mémoire.
2. Mesurer les allocations réelles. Tester la dichotomie sur le nombre de couches uniquement si la mémoire varie de façon monotone. Conditionner le cache KV, Flash Attention, experts et MTP aux capacités constatées.
3. Comparer un échantillonnage Sobol et une élimination progressive avant de décider si TPE apporte un gain. Inclure un contexte rempli avant toute élimination sur la vitesse.
4. Après chauffe, répéter les mesures à 512, 2048, 4096, 8192, 12288 et environ 15000 tokens, adaptés au contexte et à la place nécessaire pour générer. Conserver essais bruts et agrégats. Comparer le rappel et le respect des consignes à une référence KV non quantifiée.
5. Normaliser sur une échelle commune orientée vers le meilleur résultat. Pondérations initiales ajustables de 30 % pour la génération, 25 % pour le contexte long, 20 % pour les indicateurs de qualité, 10 % pour le prompt, 10 % pour l’efficacité énergétique et 5 % pour la marge mémoire. Publier les métriques absentes et renormaliser sur le même sous-ensemble pour tous les candidats. Une stabilité inconnue empêche la sélection.

Les objectifs performance, qualité et énergie nécessiteront leurs propres critères. Aucun essai lourd automatique.
