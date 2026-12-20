# Feuille de route

1. En cours — CLI, inventaire, GGUF et génération de contrôle disponibles. Compléter les mesures matérielles, qualifier HIP et étendre la validation Qwen4.
2. En cours — benchmarks isolés, annulation, monitoring et SQLite disponibles. Reprise explicite, seuils RAM et VRAM, plafond virtuel et diagnostic OOM initial disponibles. Compléter les mesures par token et la validation sous contraintes réelles.
3. Priorité MoE — recherche par couche et placement des experts disponibles. Quick validé sur deux GGUF Qwen4 complets à Kaji. Étendre les contrôles de qualité à contexte long. Quick, Deep, classement Balanced partiel et profils SQLite disponibles. Compléter les mesures de qualité et énergie, les objectifs, la reprise et la revalidation. Voir OPTIMIZER.md.
4. API de texte, TLS, authentification réseau, gestion en lecture seule et unité utilisateur disponibles. Pilotage distant des modifications à développer.
5. Client Qt6 avec Sora UI : catalogue, réglage et discussion disponibles. À faire : enregistrement des discussions, recherche d’autres modèles sur Hugging Face, essai sur la RX 7800 XT.
6. Paquets DEB et RPM. Poursuivre les essais de mise à jour et de fonctionnement sur matériel cible.
