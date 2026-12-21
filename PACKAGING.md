# Distribution Linux amd64

Construire avec `bash packaging/build.sh`, puis `bash packaging/rpm.sh`. Le second script réutilise la préparation du premier. Résultats dans target/packages et target/packages/rpm/RPMS/x86_64. Utiliser un compilateur C++17, Qt6 base et declarative (développement et outils), pkg-config, cmake, cargo récent, dpkg et rpm. Le module Sora.UI est lu dans ../Sora/ui et installé dans un répertoire privé.

La compilation du client avec accès web utilise C++20, Qt HTTP Server et Qt SVG 6.8, ainsi que libqrencode. Sur Debian 13, prévoir `qt6-httpserver-dev qt6-websockets-dev qt6-svg-dev libqrencode-dev`. Les ressources web sont incluses par `rcc`. Les dépendances d’exécution web concernent le paquet graphique.

Fournir dans SHINKA_ENGINE_ARCHIVE l’archive llama-b13530-bin-ubuntu-vulkan-x64.tar.gz de https://github.com/ggml-org/llama.cpp/releases/tag/b13530 ou conserver celle du cache sur Kaji. Le script contrôle le SHA-256 avant extraction. Les bibliothèques et exécutables CPU/Vulkan utilisés sont installés avec la licence MIT sous /usr/lib/shinka/engine et /usr/share/doc/shinka-engine. Aucun modèle dans les paquets. Une nouvelle version de llama.cpp exige une nouvelle empreinte, une révision du paquet moteur et de nouveaux tests.

- shinka-engine fournit llama-completion, llama-tokenize et llama-server.
- shinka-cli fournit /usr/bin/shinka et SQLite embarqué.
- shinka-server ajoute l’unité systemd utilisateur et la documentation réseau.
- shinka fournit le client Qt/QML, les composants Sora UI, le lanceur et son icône.

La distribution DEB est prévue pour le dépôt privé Sora. Le paquet moteur DEB est versionné séparément (13530-1). Les RPM locaux portent la version applicative. Aucune activation automatique du serveur. Données utilisateur dans le répertoire XDG de Shinka. Un retrait des paquets conserve les profils et les poids. Les binaires RPM utilisent la compilation Debian, testée en conteneur Fedora. La reproductibilité bit à bit et la distribution publique ne sont pas validées.
