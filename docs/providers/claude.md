# Quotas Claude Code

Les nouvelles sources Claude Code Desktop et Hub utilisent la CLI native Anthropic. La collecte lit les quotas de l’abonnement dans le profil choisi. Le Hub Linux conserve un profil distinct par source gérée. Les anciennes sources Hub configurées par l’opérateur gardent leur collecteur `/usage` interactif et leur historique.

## Connexion

- Sur cet ordinateur, installez Claude Code puis lancez `claude auth login --claudeai` dans un terminal. Le profil par défaut suffit. Pour un profil dédié, donnez le même `CLAUDE_CONFIG_DIR` au terminal et à la source Zanryo.
- Sur le Hub, créez la source depuis Desktop, puis exécutez la commande affichée avec le compte système du Hub dans son terminal ou via SSH. Ouvrez le lien de la CLI dans votre navigateur. Si elle affiche une invite de saisie, collez le code du navigateur directement dans le terminal de Claude Code. Revenez dans Desktop pour tester la collecte. Les identifiants restent dans le profil géré par la CLI sur le Hub. [Authentification à distance dans Claude Code](https://code.claude.com/docs/en/troubleshoot-install#oauth-login-fails-in-wsl2-ssh-or-containers)

## Collecte structurée

Zanryo envoie uniquement la requête de contrôle `get_usage` avec `skip_behaviors: true` au processus en mode `stream-json`. La CLI gère sa propre session. Zanryo vérifie le compte et l’organisation avec `auth status --json` avant et après la lecture et conserve une empreinte ou un alias. Le contrôle est expérimental et sa disponibilité dépend de la version de Claude Code. [Changelog de l’Agent SDK Anthropic](https://github.com/anthropics/claude-agent-sdk-typescript/blob/main/CHANGELOG.md#03169)

Le binaire Windows 2.1.289 retire `rate_limits.limits[]` quand il reprend ses données de secours après un échec de lecture. Il peut servir un instantané d’une réponse serveur âgé de moins d’une minute. Zanryo exige ces lignes structurées et conserve la dernière observation valide si elles sont absentes. Il relève le pourcentage utilisé, le reset s’il est fourni, ainsi que les fenêtres de session, hebdomadaires et hebdomadaires par modèle ou surface présentes dans la réponse. Les crédits payants et les coûts de session sont distincts des quotas d’abonnement.

## Validation

Le protocole et la réponse sans session ont été vérifiés sur Claude Code 2.1.289 sous Windows avec un profil temporaire vide. Les réponses avec fenêtres, les erreurs et les changements de compte sont couverts par des fixtures.

Lors de la lecture autorisée sur une session Windows existante, le contrôle d’identité initial a réussi. Le contrôle `get_usage` a répondu avec `rate_limits_available: true` et `rate_limits: null`. L’initialisation préalable du protocole a également abouti à une réponse sans fenêtre. Zanryo a signalé l’absence de quotas récents. La collecte structurée avec un abonnement réel, la connexion navigateur du Hub et Desktop Linux restent à valider.

Le 10 novembre 2026, le binaire Linux 2.1.289 a émis son lien officiel et son invite de code depuis un profil vierge, avec stdin et stdout raccordés par pipes. Le processus a été arrêté avant l’autorisation. Dans ce profil, `auth status` confirme l’absence de session et `get_usage` indique que les quotas d’abonnement sont inaccessibles. Un profil qui annonce cet accès mais renvoie un quota vide produit un diagnostic différent.
