# Collecte multi-fournisseurs — Desktop et Hub

État vérifié le 6 novembre 2026. Le code ajoute Claude Code, Antigravity et Grok Build aux deux moteurs natifs. Le niveau de preuve diffère selon le fournisseur : un test de protocole simulé ne valide ni un abonnement ni une connexion navigateur réelle.

## Fonctionnement et preuves

| Fournisseur | Desktop local | Hub autonome Linux | Configuration depuis Desktop |
| --- | --- | --- | --- |
| Codex | Collecteur existant conservé, tests de régression | Collecteurs existants conservés, tests de régression | Profil local et autorisation distante par code conservés |
| Claude Code | Collecteur structuré implémenté et testé sur fixtures ; essai Windows 2.1.289 sans quotas exploitables | Nouveau collecteur structuré testé avec processus simulés ; ancien collecteur interactif conservé | Profil local ou création d’un profil Hub, instructions de connexion en terminal, test distant |
| Antigravity | Collecteur implémenté, parseurs et processus testés ; CLI absente du poste Windows de validation | **Lecture authentifiée réussie avec le collecteur Go et agy 1.4.0**, en processus isolé sur la VM ; ordonnanceur testé avec mocks | Profil local ou Hub, découverte CLI, instructions de connexion en terminal, test distant |
| Grok Build | Collecteur ACP implémenté et testé avec processus simulés ; essai Windows 1.0.41 bloqué faute de session exploitable | Collecteur, persistance et API testés avec mocks ; abonnement réel non validé | Profil local ou Hub, connexion `login --device-auth` dans le terminal, test distant |

Desktop Linux complet n’a pas été compilé ni essayé graphiquement. Les nouvelles connexions navigateur des profils Hub n’ont pas été effectuées. Aucun nouveau code n’a été déployé dans le service actif.

Les lectures sur sessions existantes ont été explicitement autorisées. Antigravity a fourni quatre fenêtres : pools Gemini et Claude/GPT, chacun avec 5 heures et 7 jours, 100 % restants déclarés et des resets UTC. L’enveloppe confirmait zéro tour de modèle. Claude a répondu `rate_limits_available: true`, `rate_limits: null` ; aucune mesure n’a été enregistrée. Grok n’annonçait pas de session en cache exploitable dans l’environnement du test ; cela ne décrit pas les autres profils éventuels.

Méthodes, versions, références et limites : [Claude](providers/claude.md), [Antigravity](providers/antigravity.md), [Grok](providers/grok.md).

## Ajouter une source

Dans Sources ou l’assistant initial, choisir le fournisseur et **Cet ordinateur** ou **Mon Hub**.

- **Cet ordinateur** : vérifier la CLI, se connecter soi-même dans la CLI officielle, puis ajouter la source. La première lecture démarre dans le moteur Rust. Les options avancées acceptent un exécutable natif et un profil absolu, pas une commande shell avec arguments.
- **Mon Hub** : connecter d’abord le Hub. Desktop lit ses capacités, prépare un répertoire privé de profil et affiche la commande de connexion. L’utilisateur l’exécute dans son terminal SSH sous le même compte système que le Hub, puis termine la connexion fournisseur. Le bouton de test lit les quotas. La collecte périodique n’est activée qu’après un premier test et un enregistrement réussis.

La vérification de disponibilité recherche le fichier CLI ; elle ne connecte pas de compte et ne prouve pas la disponibilité d’un quota. Les identifiants Windows ne sont jamais copiés au Hub. Desktop ne reçoit ni ne soumet les codes de connexion des trois nouveaux parcours. Codex conserve son parcours distant par code existant.

Fermer la WebView dans le tray ne suspend pas l’ordonnanceur Rust. Quitter Desktop ou éteindre Windows arrête les lectures locales. Le Hub possède son propre ordonnanceur Go, ses profils Linux et sa base SQLite ; il n’a besoin d’aucun Desktop allumé.

## Installation opérateur Hub

Les CLI doivent être installées par l’opérateur et accessibles au compte système du Hub. Aucune installation automatique n’est ajoutée. Un conteneur doit disposer explicitement de ces binaires et d’un volume persistant pour les profils ; les images existantes n’ont pas été modifiées pour embarquer les nouvelles CLI.

| Paramètre serveur | Valeur par défaut | Usage |
| --- | --- | --- |
| `HUB_PROVIDER_DATA_DIR` | `HUB_DB` suivi de `.providers` | Racine privée des nouveaux profils gérés |
| `HUB_CLAUDE_BINARY` | `claude` | CLI Claude existante, également utilisée pour les nouveaux profils |
| `HUB_ANTIGRAVITY_BINARY` | `agy` | CLI Antigravity native |
| `HUB_GROK_BINARY` | `grok` | CLI Grok Build native |

Les profils sont créés avec permissions `0700`, identifiant aléatoire et isolation par espace/source. Les champs HTTP ne permettent pas de choisir un exécutable ou un chemin système. Les commandes affichées contiennent des chemins cités pour le shell Linux et ne sont pas exécutées par Desktop. La configuration Claude historique par environnement reste prise en charge.

La migration SQLite ajoute `managed_providers` et son index d’identité en version 9. Les migrations et la conservation d’historique sont testées avec des bases temporaires. Un ancien exécutable Hub ne prend pas en charge cette version : prévoir une sauvegarde avant toute future mise à niveau réelle. Aucune base active n’a été ouverte ou migrée pendant cette mission.

## Contrat et compatibilité

- `Source.provider` : `codex`, `claude`, `antigravity`, `grok`. Une source ancienne sans ce champ reste Codex. `profile_dir` est facultatif ; Codex conserve `codex_home`.
- Les fenêtres conservent `kind: subscription`, un `bucket` stable, un nom de fenêtre, un pourcentage utilisé reçu et un reset facultatif. `window_minutes` est désormais facultatif. Une durée inconnue s’affiche « Période non précisée » ; un pourcentage absent ne devient jamais zéro.
- Les mesures locales ajoutent `provenance` et `identity_kind` facultatifs. Claude utilise compte/organisation vérifiés avant et après ; Grok utilise l’identité du cache CLI ; Antigravity utilise le chemin canonique du profil pseudonymisé, car sa réponse ne fournit pas de compte. Changer de compte Google dans le même profil ne peut donc pas être détecté : utiliser un profil distinct par compte.
- Les pools partagés ne sont pas dupliqués par modèle. Grok conserve une seule clé de pool stable même quand l’indicateur facultatif de partage manque. Les crédits achetés et la dépense API ne sont pas convertis en quota d’abonnement.
- Un échec conserve la dernière mesure valide, sa date et l’historique ; l’interface indique son ancienneté ou l’échec. Les erreurs arbitraires des CLI ne sont pas affichées au client.
- Les anciennes routes Hub demeurent disponibles. L’envoi Desktop retire les nouveaux champs de provenance/identité pour rester compatible avec leur contrat strict. Une observation dont au moins une durée est inconnue reste entièrement locale, avec ses alertes locales, car les anciens Hubs refusent ce format. Le nouveau Hub sait stocker les durées inconnues de ses collectes autonomes.
- Le fichier local reste en version 1 avec champs facultatifs. Les anciennes configurations sont lisibles ; un retour à un ancien Desktop après sauvegarde de nouveaux champs peut être refusé par sa désérialisation stricte.

Nouvelles routes, toutes sous authentification Bearer et limitées à l’espace :

| Route | Fonction |
| --- | --- |
| `GET /v1/provider-capabilities` | Disponibilité des CLI Claude, Antigravity et Grok ; parcours `terminal` |
| `POST /v1/provider-sources` | Corps `{id,label,provider}` ; création inactive, au plus 32 profils par espace |
| `GET /v1/provider-sources/{id}` | État et commande de connexion du profil géré |
| `POST /v1/provider-sources/{id}/test` | Lecture explicite, au plus une par minute/source ; activation après succès |

Commandes Tauri : `provider_availability`, `get_hub_provider_capabilities`, `create_hub_provider_source`, `get_hub_provider_source` (paramètre `test`). Les anciens Hubs ne proposant pas ces routes gardent le parcours Codex ; les nouvelles créations distantes sont désactivées avec une explication.

## Alertes et identité

La refonte des règles par source est conservée : une règle couvre la source entière, chaque fenêtre est évaluée séparément. Pour les observations synchronisées, le Hub est l’émetteur des alertes. Ses destinations et règles doivent donc être configurées. Une panne réseau ne déclenche pas un basculement temporaire qui rejouerait les mêmes seuils sur Desktop.

Si le même compte est collecté indépendamment par Desktop et le Hub, sélectionner explicitement la source Hub correspondante dans la configuration locale. Cette liaison réserve les alertes au Hub, arrête la mise en file locale et suspend les éléments déjà en attente sans supprimer l’historique. Elle subsiste pendant une panne ou une désactivation temporaire. Un changement d’URL, de clé effective ou un import efface cette liaison ; la source peut aussi être déliée dans ses options. Une requête déjà envoyée avant le changement ne peut pas être rappelée.

Les identités pseudonymisées diffèrent entre moteurs ; une association automatique Desktop/Hub n’est pas fiable. La liaison est donc déclarée par l’utilisateur. Une même identité dans deux nouveaux profils Hub est refusée ; les comptes Claude sont aussi comparés au collecteur historique. Une identité déjà attribuée reste réservée même si l’enregistrement de la première mesure échoue. Une collision entre ID géré et source configurée par environnement bloque la collecte concernée.

## Limites assumées

- Les protocoles structurés Claude et Grok sont expérimentaux/internes. Les essais ne permettent pas de promettre leur fonctionnement avec tous les abonnements. Aucune génération ni récupération de cookies navigateur ne sert de repli. La négociation ACP Grok avec une session réellement connectée reste à valider.
- Antigravity accepte les versions stables 1.1.11 à 1.5.2 auditées. Le profil refusant les commandes slash ou sélectionnant un fournisseur API est rejeté. Une modification externe des réglages entre vérification et démarrage reste une course possible ; ne pas éditer ce profil pendant une lecture.
- Un nouveau profil Hub nécessite encore un terminal : le parcours est piloté et testé depuis Desktop, mais la connexion n’est pas entièrement intégrée dans la WebView.
- L’API des nouveaux profils ne propose pas encore de suppression ni de pause individuelle. Les données et identifiants du profil ne sont pas supprimés automatiquement.
- Les tests Rust de lecture de sessions sont marqués `ignored` ; leur activation nécessite une autorisation explicite.

## Vérification et livraison locale

Frontend : `bun run check` (aucune erreur/avertissement), `bun test tests` (54 réussites), `bun run build`. Rust Windows : `cargo fmt --all --check`, `cargo test --test backend` (75 réussites, 5 tests explicites ignorés). Hub Linux : `HUB_LIVE_TEST=0 go test ./...`, `go test -race ./...`, `go vet ./...` et build de `cmd/zanryo-hub`, tous réussis. Les avertissements Rust restants concernent des symboles inutilisés dans le harnais backend et le message du linker Windows.

Les suites couvrent parseurs, absence de pourcentage, durée/reset inconnus, pools partagés, authentification API refusée, sortie bornée, timeout, descendants, profil privé, isolation des espaces, migration, historique conservé, collisions Claude historique/géré et propriété des alertes. Le scénario d’arrêt de descendants Antigravity a été exécuté sous Linux dans un harnais Rust minimal et dans les tests Go ; le Job Object Windows est compilé, mais ce scénario Windows spécifique reste non vérifié.

Une instance Tauri Windows avec identifiant distinct a vérifié l’assistant dans une fenêtre de 760 × 620 : quatre fournisseurs, découverte CLI absente, Hub non connecté, formulaire et pied accessibles. La capture est conservée localement sous `.git/multi-providers-validation/screenshots/tauri-hub-unavailable.png` ; ce n’est pas un écran de quotas réels. L’instance de validation a été arrêtée.

Windows travaille sur `feat/multi-providers`, issue de `cccfad2` et conservant cette refonte UX. Le checkout Linux de développement travaille sur `feat/multi-providers-hub`, issu de `32bd2bc`. Les changements Hub ont été transférés par patch Git puis copies ciblées SSH/SCP, formatés et testés sous Linux, puis recopiés à l’identique sur Windows. Chaque branche reçoit un commit local ; aucune synchronisation GitHub n’est supposée. Aucun push, merge dans `main`, release ou déploiement ; aucun accès au Hub actif sur le port 17007.
