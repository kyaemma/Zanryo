# Journal de validation Zanryo Complete

État au 10 novembre 2026. Ce journal sépare les essais de provisionnement, l’utilisation réelle de Desktop et les lectures de quotas après consentement.

## Hub de test et fenêtre Tauri

- L’instance Docker de validation a démarré sur un volume neuf, avec les quatre CLI à l’état `absent` et une liste vide sur `GET /v1/sources`.
- La fenêtre Tauri Windows a été lancée sous l’identifiant de test `fr.kyaemma.zanryo.qa.complete20261110`, avec ses propres données et une clé Zanryo initialement en mémoire. Elle a accédé uniquement au Hub de test par le tunnel SSH `127.0.0.1:27007`. La clé de QA a ensuite été enregistrée dans le coffre Windows. À la relance de la nouvelle version de Desktop à 07:42 UTC, la connexion Hub a été retrouvée sans ressaisie.
- Depuis l’interface, **Préparer Codex sur le Hub** a installé la version **0.167.0**. La source **Codex validation** a été créée depuis cette même fenêtre. Le bouton d’autorisation a ouvert le navigateur sur le parcours officiel OpenAI.
- Le compte déjà connecté a été sélectionné et l’autorisation officielle a été validée dans le navigateur, conformément à la délégation explicite. Le Hub a ensuite renvoyé l’état `succeeded` et enregistré sa première lecture de quotas.

### Première lecture Codex

| Mesure UTC | Fenêtre reçue | Utilisé | Restant | Réinitialisation UTC | État |
| --- | --- | --- | --- | --- | --- |
| `2026-11-10T07:05:45.201495671Z` | `primary`, 10 080 minutes (7 jours) | 34 % | 66 % | `2026-11-11T20:59:36Z` | `ok` |

Le fournisseur a renvoyé une seule fenêtre. L’instance Tauri de QA a été fermée à 07:07:48 UTC. À `2026-11-10T07:10:56.948559993Z`, le Hub a relevé automatiquement 35 % utilisés et 65 % restants sur la même fenêtre de 10 080 minutes. L’état était `ok`.

Le conteneur de QA a été arrêté puis recréé avec le même volume à 07:11:50 UTC. Une nouvelle mesure à `2026-11-10T07:11:52.890245749Z`, toujours avec Desktop fermé, a confirmé 35 % utilisés, 65 % restants et l’état `ok`. Cette reprise vérifie la persistance de la session Codex et la collecte autonome après recréation.

### Connexion et première lecture Antigravity

Depuis la même fenêtre Tauri, la préparation a installé **agy 1.5.2** et la source **Antigravity validation** a été créée sur le Hub. La première tentative Google a expiré à l’issue du délai de test de deux minutes. Après relance dans Desktop, l’autorisation officielle a été validée dans le navigateur conformément à la délégation, puis le code a été transmis par le champ protégé de Desktop. Le bouton de lecture des quotas est devenu disponible et a été utilisé.

Le Hub a enregistré quatre fenêtres avec l’état `ok` à `2026-11-10T07:24:16.6107406Z`.

| Pool | Fenêtre | Utilisé | Restant | Réinitialisation UTC |
| --- | --- | --- | --- | --- |
| `3p` | 5 h, 300 minutes | 0 % | 100 % | `2026-11-10T12:24:15Z` |
| `3p` | 7 jours, 10 080 minutes | 0 % | 100 % | `2026-11-17T07:24:15Z` |
| `gemini` | 5 h, 300 minutes | 0 % | 100 % | `2026-11-10T12:24:15Z` |
| `gemini` | 7 jours, 10 080 minutes | 0 % | 100 % | `2026-11-17T07:24:15Z` |

À `2026-11-10T07:39:37.429809391Z`, le Hub a de nouveau enregistré les quatre fenêtres, avec 0 % utilisés, 100 % restants et l’état `ok`. Desktop était fermé depuis 07:38:29 UTC.

Après l’expiration constatée en QA, la limite Hub d’une tentative Antigravity est passée de deux à dix minutes. Une sonde avec `agy acp --login` 1.5.2 a confirmé que la CLI attendait encore après 600 secondes sur un profil vierge. Le compte à rebours indique l’échéance du Hub. Le fournisseur peut faire expirer son autorisation plus tôt.

### Connexion Claude Code et absence de quotas

Desktop a préparé **Claude Code 2.1.289** et créé la source **Claude validation**. L’autorisation a été validée sur le site officiel Claude conformément à la délégation, puis le code a été transmis par le champ protégé de Desktop. L’interface a confirmé la connexion fournisseur. La lecture a affiché « Aucun quota récent exploitable ». La source est restée en attente d’une première mesure et la collecte autonome est restée inactive.

Une lecture de diagnostic a rejoué le contrôle `get_usage` dans le même profil privé du conteneur QA. L’identité d’abonnement a été vérifiée avant et après la lecture. La CLI a renvoyé un contrôle réussi avec `rate_limits_available: true` et `rate_limits: null`. Le collecteur a donc reçu une réponse dépourvue de fenêtres. La cause de cette absence n’est pas indiquée dans le protocole.

### Connexion Grok Build et réponse de quota incomplète

Desktop a préparé **Grok Build 1.0.41** et créé la source **Grok validation**. L’autorisation par code d’appareil a été validée dans le navigateur sur le site officiel xAI conformément à la délégation. La lecture depuis Desktop n’a trouvé aucun quota. La source est restée en attente d’une première mesure.

Dans le même profil privé, le diagnostic ACP a confirmé une session et une identité stables avant et après l’appel `_x.ai/billing`. L’appel a réussi et fourni des informations de période et de facturation unifiée. Les champs de pourcentage `creditUsagePercent` et `productUsage` étaient absents, ainsi que le niveau d’abonnement. Ces informations de période ne permettent pas d’établir le quota inclus. La collecte autonome n’a pas été activée.

### Recréation du Hub sur le même volume

Après recréation avec la nouvelle image, les quatre CLI étaient prêtes et leurs versions inchangées. Codex a relevé 41 % utilisés et 59 % restants à `2026-11-10T07:42:00.386779462Z`, avec l’état `ok`. Son intervalle de six minutes et son état actif ont été conservés. Antigravity a repris les quatre fenêtres à `2026-11-10T07:42:03.615750575Z`, avec 0 % utilisés, 100 % restants et l’état `ok`. Les historiques Codex (9 lignes) et Antigravity (20 lignes) contenaient chacun la première et la dernière mesure de l’essai.

Les sondes Claude et Grok ont retrouvé leurs sessions et une identité stable avant et après chaque contrôle. Claude a de nouveau renvoyé `rate_limits_available: true` et `rate_limits: null`. Grok a renvoyé une période de facturation sans pourcentage global ni lignes de quota produit. Sa source était toujours en pause, désactivée et en attente d’une première mesure.

## Gestion des sources et historique dans Tauri

- L’intervalle Codex est passé de cinq à six minutes depuis **Gérer la source**. La lecture de l’API a confirmé l’enregistrement. Après confirmation de la pause, la source était désactivée, prête et en pause, avec sa dernière mesure conservée. La réactivation depuis Desktop a rétabli la collecte active.
- La pause Grok a été confirmée depuis la même interface. La source reste désactivée et attend sa première mesure exploitable avant activation.
- L’aperçu affichait les quotas réels Codex et Antigravity. L’historique Antigravity affichait trois mesures pour les fenêtres suivies. [Aperçu des quotas](validation/complete-20261110/overview-real-quotas.png) · [Historique Antigravity](validation/complete-20261110/history-antigravity.png)

## Vérification Docker indépendante

Les variantes Docker texte et image ont été construites. Le service s’exécute sous le compte Hub sans privilèges root. La variante image a rendu un PNG avec resvg sous l’UID 100. Un volume Docker neuf a reçu les versions épinglées des quatre CLI en environ 25 secondes. Après recréation avec le même volume et le réseau coupé, Codex 0.167.0, Claude Code 2.1.289, Antigravity 1.5.2 et Grok Build 1.0.41 ont tous répondu à `--version`. [Détail du provisionnement](complete-provisioning.md#vérification-du-provisionnement)

## Notifications isolées

Un faux Discord TLS était joignable sur un réseau Docker interne sous l’alias `discord.com`. Seul le Hub de test faisait confiance à son autorité de certification. La sortie réseau était séparée et le service simulé restait accessible uniquement à l’intérieur du réseau de test.

Le test manuel par l’API Hub a produit un PNG. Une observation synthétique à 95 % a ensuite déclenché l’alerte automatique. Le faux Discord a reçu les deux requêtes et a répondu HTTP 200 à chacune.

Depuis **Hub → Alertes** dans Tauri, le webhook factice a été enregistré et le test manuel accepté. Le service simulé a reçu la troisième requête à `2026-11-10T07:35:59.378608630Z`, avec la bannière PNG fixe du test. La règle personnalisée Codex à 30 % a été enregistrée depuis la même interface puis confirmée par l’API. [Réglages et test de notification](validation/complete-20261110/hub-alerts.png)

Desktop était fermé depuis `2026-11-10T07:38:29.381603Z`. Une source distincte **TEST SYNTHÉTIQUE — notification uniquement** a enregistré 20 % à `07:41:09.580963Z`, sans notification, puis 95 % à `07:41:09.960311Z`. Le faux Discord a reçu une alerte texte à `07:41:09.973868761Z`. Une nouvelle observation à 95 % à `07:41:10.348806Z` n’a généré aucun doublon. L’historique de la source synthétique a été conservé et les mesures réelles sont restées intactes. Après recréation, la règle Codex à 30 % était toujours présente et le faux Discord comptait toujours quatre requêtes. L’alerte synthétique n’a pas été renvoyée et aucune alerte rétroactive Codex n’a été envoyée.

## Suites exécutées

| Périmètre | Vérification | Résultat |
| --- | --- | --- |
| Hub Go | `go test ./...`, `go test -race ./...`, `go vet ./...` | Réussis. Race et vet également validés avec la nouvelle limite d’authentification. |
| Frontend | `bun run check`, `bun test tests`, `bun run build` | Zéro erreur et zéro avertissement au contrôle. 55 tests réussis. Build réussi. |
| Frontend, libellés et pause | `bun test tests/experience.test.ts` | Quatre tests réussis après les changements de libellés. Le cas de pause conserve la jauge datée et affiche l’état désactivé. |
| Rust Windows | `cargo fmt --all --check`, `cargo check --lib`, `cargo test --test backend` | Format et contrôle de bibliothèque réussis. Après fermeture de la fenêtre QA, la suite backend passe directement avec Cargo. 79 tests réussis, 5 ignorés. |
| Tauri Windows | `bun tauri build --debug --no-bundle --config .git/complete-validation/tauri-qa.json` | Build réussi avec les ressources frontend compilées et embarquées. |

Les essais des binaires officiels sur profils neufs et les limites des collecteurs sont documentés séparément. [Preuves par fournisseur](complete-provider-proofs.md)

La mise en pause avant la première mesure est couverte par un test Go et par l’essai de la source Grok dans Tauri.

## Cas de bout en bout restants

Obtenir une première mesure exploitable pour les profils Claude Code et Grok Build déjà connectés. Les réponses observées ne fournissaient pas de quota interprétable, y compris après recréation du Hub.

## Traçabilité Git

Les commits Hub locaux Windows `4d81da0` et `fa7a6c1` correspondent aux commits Linux `44e903f` et `5feb2cd`, avec un `git patch-id --stable` identique pour chaque paire. Le commit Desktop local est `f3b4faf`. Aucun push. Les essais Docker et Tauri ont utilisé les environnements de test isolés. Le Hub de production est resté intact.
