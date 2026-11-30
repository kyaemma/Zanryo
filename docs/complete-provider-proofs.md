# Preuves fournisseurs Zanryo Complete

Vérifications du 10 novembre 2026. Les premières sondes sur profils temporaires vierges, sans consentement, ont été complétées par un parcours Tauri réel sur un Hub Docker neuf. Les quatre autorisations officielles ont abouti sous délégation explicite de l’utilisatrice. Toutes les lectures restent sans tour de modèle. [Journal des essais réels](complete-validation.md)

| Fournisseur | Binaire Linux vérifié | Protocole et réponse sans session | Quotas sur abonnement |
| --- | --- | --- | --- |
| Codex | 0.167.0 | App Server initialise correctement, `account/read` renvoie `account: null`, et `account/rateLimits/read` refuse la lecture. Le mode distant par code est documenté. | Profil Complete connecté : une fenêtre réelle de 7 jours ; collecte Desktop fermé et après recréation validée. |
| Claude Code | 2.1.289 | Le binaire officiel `auth login --claudeai` émet le lien navigateur et l’invite de saisie via stdout, sans PTY. L’annulation laisse le profil déconnecté. `get_usage` renvoie `rate_limits_available: false` et `rate_limits: null` sur le profil neuf. | Profil Complete authentifié avant et après recréation : `rate_limits_available: true`, `rate_limits: null`. Aucune fenêtre exploitable ; cause non précisée par la CLI. |
| Antigravity | 1.5.2 | `/usage` en mode JSON sur profil vide affiche une invite d’authentification sur stderr et attend une réponse. Les collecteurs reconnaissent cette invite et arrêtent la tentative. | Nouveau profil Complete : quatre fenêtres réelles Gemini et 3p, collecte Desktop fermé et après recréation validée. |
| Grok Build | 1.0.41 | ACP `initialize` et `_x.ai/auth/info` répondent sous Linux et Windows. Le profil vide n’a ni méthode ni principal. `_x.ai/billing` refuse la lecture, code `-32000`. | Profil Complete authentifié avant et après recréation : période de facturation unifiée, sans `creditUsagePercent`, `productUsage` ni niveau d’abonnement. Quota inclus indéterminé. |

Références des parcours officiels. [Codex App Server et code d’appareil](https://learn.chatgpt.com/docs/app-server#3b-log-in-with-chatgpt-device-code-flow), [Claude Code et OAuth sur SSH](https://code.claude.com/docs/en/troubleshoot-install#oauth-login-fails-in-wsl2-ssh-or-containers), [Antigravity et connexion SSH](https://antigravity.google/docs/install?tab=cli), [Grok Build CLI](https://docs.x.ai/build/cli/reference).

Le schéma expérimental généré par Codex 0.167.0 contient bien `workspaceRouting.chatgptAccountId`, utilisé pour identifier le workspace. Un premier lancement d’agy sur une copie temporaire inscriptible a remplacé le binaire 1.5.2 par 1.5.4. Le test répété avec 1.5.2 extrait de l’archive vérifiée et `AGY_CLI_DISABLE_AUTO_UPDATE=true` a conservé le même SHA-512 avant et après l’exécution du collecteur. [Désactivation de la mise à jour automatique d’agy](https://antigravity.google/docs/cli/troubleshooting#resolve-self-updater-locks-and-failures)

## Authentification et activation

Le lien Claude vient du processus CLI officiel. Pour la version 2.1.289, il pointe vers `https://claude.com/cai/oauth/authorize` avec le retour manuel `https://platform.claude.com/oauth/code/callback`. La CLI accepte la saisie via stdin et enregistre elle-même ses identifiants sous `CLAUDE_CONFIG_DIR`. L’état d’authentification et l’obtention de quotas constituent deux vérifications distinctes. [Identifiants Claude Code](https://code.claude.com/docs/en/authentication#credential-management), [Conditions d’intégration Anthropic](https://code.claude.com/docs/en/legal-and-compliance#authentication-and-credential-use)

Grok Build expose un code d’appareil sans transfert de session. L’état ACP peut refléter une identité en cache ou expirée. Le collecteur exige ensuite une réponse de facturation exploitable du même profil. Un pourcentage absent, une identité insuffisante ou une réponse de quota vide bloque l’activation. [État d’authentification ACP](https://github.com/xai-org/grok-build/blob/main/crates/codegen/xai-grok-shell/src/extensions/auth.rs), [Facturation Grok Build](https://github.com/xai-org/grok-build/blob/main/crates/codegen/xai-grok-shell/src/extensions/billing.rs)

Une CLI prête ou une connexion réussie reste distincte d’une première mesure. Les sessions des quatre fournisseurs ont persisté après recréation du conteneur. Le 10 novembre, Codex et Antigravity ont repris leurs collectes ; Claude et Grok sont restés sans mesure. La vérification du 30 novembre ci-dessous les mesure tous les quatre.

## Vérification du 30 novembre 2026

Hub Docker neuf (image avec moteur de rendu, commit `3dbfb6c`) sur la VM de développement, piloté depuis Zanryo Desktop sous Windows. Les quatre sources ont été ajoutées depuis **Sources → Mon Hub** : préparation des CLI absentes, autorisation officielle de chaque compte, puis première lecture lancée par le Hub dès l’autorisation.

| Fournisseur | Fenêtres reçues par le Hub |
| --- | --- |
| Codex | Une fenêtre de 7 jours (`codex/primary`). |
| Claude Code | Session de 5 heures et semaine (`claude/session`, `claude/weekly`), pour deux comptes distincts. Le contrôle `get_usage` renvoie des fenêtres depuis que la collecte structurée ne coupe plus la lecture d’usage (`dfd731f`). |
| Antigravity | Quatre fenêtres, Gemini et 3p, sur 5 heures et sur la semaine. |
| Grok Build | Le quota hebdomadaire inclus (`grok_included/weekly`). |

Toutes les fenêtres étaient à l’état `ok`. La collecte s’est ensuite poursuivie seule, à la cadence du Hub.

## Vérification du code

Les tests Rust ciblés ont validé trois cas Claude, trois cas Grok et quatre cas Antigravity. Les tests de lecture sur session réelle sont restés ignorés. Sur Linux, les tests Go ciblés et `go vet ./internal/hub` ont réussi sur une copie isolée. Un harnais temporaire a aussi appelé les trois collecteurs Go avec leurs binaires officiels et un profil vide. Chaque appel a signalé l’absence d’authentification sans produire de mesure.
