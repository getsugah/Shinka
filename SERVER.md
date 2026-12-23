# Serveur Shinka

Optimiser un modèle local puis activer le profil avec `shinka profiles activate ID`. Démarrer avec `shinka serve` ou `systemctl --user enable --now shinka.service`. Le serveur utilise le profil actif au démarrage. Après activation d’un autre profil, redémarrer le service. Un seul serveur ou benchmark à la fois par répertoire de données.

L’API écoute sur http://127.0.0.1:8787. Les applications locales peuvent l’utiliser. Pour les accès distants, utiliser un certificat de confiance dont les noms couvrent l’adresse du serveur, une clé privée protégée et un fichier de jeton aléatoire privé (mode 600). Ne jamais mettre de secret sur la ligne de commande. Exemple avec un nouveau dossier privé contenant déjà le certificat et sa clé, depuis le compte du service.

```sh
umask 077
(set -C; openssl rand -hex 32 > token)
shinka serve --bind 0.0.0.0 --port 8787 --tls-cert cert.pem --tls-key key.pem --token-file token
```

Configurer le client avec l’adresse HTTPS réelle, le jeton Bearer et le modèle `shinka`. Les appels depuis un navigateur envoyant Origin sont refusés. Les requêtes d’inférence acceptent du texte uniquement, y compris en flux. Aucune commande, URL de média ou pièce jointe. Conserver l’accès sur le réseau de confiance.

```sh
curl -fsS http://127.0.0.1:8787/health
curl -fsS http://127.0.0.1:8787/v1/chat/completions -H 'Content-Type: application/json' \
  -d '{"model":"shinka","messages":[{"role":"user","content":"Bonjour"}],"max_tokens":64}'
```

GET /v1/models, POST /v1/completions et POST /v1/chat/completions. La consultation se fait via GET /api/status, /api/hardware, /api/models, /api/profiles et /api/optimizations. Les changements de configuration et les imports restent locaux. Pour arrêter le service, utiliser `systemctl --user stop shinka.service`.

L’API accepte `tools`, `tool_calls` et le rôle `tool` au format OpenAI. Elle les transmet sans rien exécuter.

Après 30 minutes, le serveur retire la connexion HTTP réutilisable dès que sa réponse en cours est terminée. En cas de coupure, les diagnostics du relais sont écrits sur stderr. L’interface de bureau retransmet sur son propre stderr celui du serveur et de llama-server. Pour conserver ce journal lors d’un lancement manuel, lancez `shinka-ui 2>shinka-session.log` depuis un terminal. Avec le service systemd utilisateur, consultez `journalctl --user -u shinka.service`.

`shinka serve --profile ID --activate` démarre un profil et le retient pour les démarrages suivants.

`reasoning_effort` (none, low, medium, high), `thinking_budget_tokens` et `timings_per_token` sont acceptés. `none` coupe la réflexion, y compris pour gpt-oss. `serve --context N` réduit le contexte sans nouveau réglage.

Réglages du moteur, sans nouveau profil : `--batch`, `--ubatch`, `--kv-type`, `--kv-place`, `--flash`, `--prompt-cache`, `--draft none|mtp|ngram`, `--draft-tokens`, `--expert-cache`, `--gpu-layers`, `--cpu-experts`, `--threads`. Voir `shinka serve --help`. `--draft mtp` exige un modèle contenant une couche MTP.
