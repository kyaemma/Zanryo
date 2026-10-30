# Expérience Claude Code Linux — 30 octobre 2026

## Résultat

Claude Code Linux 2.1.311 et un abonnement Pro ont été testés avec `CLAUDE_CONFIG_DIR=/tmp/zanryo-claude-linux-experiment`, distinct des profils habituels. La connexion a été approuvée par la personne utilisatrice dans le navigateur officiel. Aucun jeton fournisseur n'a été extrait, copié ou utilisé directement. Aucun prompt d'inférence n'a été envoyé.

Deux instances interactives distinctes, sans conversation reprise, ont exécuté `/usage` puis ont été fermées. L'écran indique pour chaque session 0 entrée, 0 sortie et 0 seconde d'API. Les deux lectures ont montré 0 % pour la session et 58 % pour la semaine tous modèles. Après rafraîchissement, les resets affichés étaient le 30 octobre à 21:19 UTC et le 31 octobre à 16:59 UTC. Les heures et pourcentages sont ceux affichés par la CLI, à la minute et au pourcentage près. Une troisième lecture a confirmé les mêmes résultats avec `TZ=UTC`.

Un essai séparé avec un proxy local inaccessible a affiché les valeurs en cache et le message `Showing last-known usage ... (could not refresh)`. Cette indication interdit de considérer ces valeurs comme fraîches. Le collecteur attend d'avoir observé `Refreshing` puis sa disparition, et rejette les écrans d'échec ou incomplets ; il peut donc échouer si la CLI rafraîchit trop vite pour que le témoin soit observé. Il ne reste pas de processus Claude permanent.

La durée de cinq heures et la durée hebdomadaire proviennent de la [documentation Anthropic sur les limites](https://support.claude.com/en/articles/11647753-how-do-usage-and-length-limits-work). Le fuseau UTC évite les ambiguïtés de changement d'heure ; l'année et, pour la session, la date sont reconstituées sous contrainte d'un reset proche. Aucune précision inférieure à la minute ne peut être garantie.

## Hub et contrat HTTP

Instance éphémère : base neuve `/tmp/zanryo-hub-claude-test/hub.db`, processus tmux `zanryo-hub-claude-test`, écoute `127.0.0.1:7007`, profil dédié ci-dessus. La clé Bearer temporaire figure uniquement dans `/tmp/zanryo-hub-claude-test/key.json` (répertoire 0700, fichier 0600). Un second espace temporaire a servi au test d'isolation, puis sa clé a été révoquée. Ces chemins sous `/tmp` ne survivent pas nécessairement à un redémarrage ou à un nettoyage système.

Les routes existantes suffisent ; les routes de données exigent `Authorization: Bearer <clé>` et renvoient `Cache-Control: no-store` :

- `GET /v1/sources` découvre `local-claude` avec `provider: claude`, `origin: hub`, le libellé, les dates et une éventuelle erreur générique.
- `GET /v1/latest?source=local-claude` renvoie les mesures `session` (300 minutes) et `weekly` (10080 minutes), `kind: subscription`, `unit: percent`, `used`, `remaining`, `resets_at` facultatif en RFC 3339 UTC, `collected_at`, provenance et `status: ok` ou `stale`.
- `GET /v1/history?source=local-claude&limit=100` renvoie l'historique existant. Les réglages et alertes utilisent les routes Hub existantes. `GET /health` est public et ne prouve que la santé de SQLite.

La source est liée à un seul espace et un seul profil ; un marqueur lie ce profil à la base, à l'espace et à la source. L'identité d'abonnement est contrôlée avant et après la collecte et son alias est épinglé dans SQLite. Une erreur ou une identité changée rend les mesures périmées. La clé Bearer ne donne accès qu'à son espace. L'API n'expose pas le répertoire Claude ni les identifiants bruts du compte. Aucune route de connexion Claude n'est fournie : l'authentification initiale reste une opération locale officielle et personnelle.

Configuration expérimentale : `HUB_CLAUDE_ENABLED=true`, `HUB_CLAUDE_SPACE=<id de clé>`, `HUB_CLAUDE_CONFIG_DIR=<chemin absolu privé>`, `HUB_CLAUDE_BINARY=<binaire>`, et éventuellement `HUB_CLAUDE_SOURCE` et `HUB_CLAUDE_LABEL`. Le répertoire du profil doit être privé et appartenir à l'utilisateur du Hub ; son sous-répertoire `work` doit être privé et préalablement approuvé dans la CLI. `tmux`, Claude Code et les paramètres Hub habituels sont nécessaires. Chaque collecte crée un terminal éphémère ; le Hub n'ouvre pas les fichiers de credentials. Utiliser un profil distinct par espace/source, ne pas supprimer le marqueur de liaison pour réutiliser un profil, et protéger base et profil.

## Vérifications et limites

- Tests Go `go test ./...`, `go vet ./...`, test de collecte réelle `ZANRYO_TEST_CLAUDE_DIR=... go test -run '^TestLiveClaude$' -count=1 -v ./internal/hub`.
- `GET /v1/sources` et `/v1/latest` testés avec la clé ; 401 sans clé ; source et mesures invisibles dans un autre espace.
- `ss` confirme le Hub sur localhost:7007 et SSH à l'écoute sur le port 22. Le tunnel depuis Windows reste à vérifier par l'utilisateur ; un SSH local non interactif sur VM-DEV ne dispose pas de clé autorisée.
- Expérience validée sur Pro seulement. Une fenêtre hebdomadaire additionnelle, possible sur certains abonnements Max, est délibérément rejetée plutôt qu'ignorée ; Max n'est pas validé. Le format textuel, la langue, l'onboarding, les libellés et le témoin de rafraîchissement dépendent de la version de Claude Code ; tout changement peut interrompre la collecte. Les tests hors ligne et d'interface ne garantissent pas les comportements futurs du fournisseur.
- La collecte produit des valeurs arrondies, pas une API structurée officielle. Les fenêtres non reconnues sont refusées. Il n'existe aucune garantie d'exactitude à la seconde ni de disponibilité en cas de changement de CLI. `resets_at` peut être absent pour une session à 0 % sans reset affiché.
- Aucune destination d'alerte externe n'a été configurée ou testée en conditions réelles ; le collecteur réutilise le mécanisme existant. Aucun Docker, push ou merge.
