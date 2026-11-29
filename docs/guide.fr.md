# Guide d’utilisation de Zanryo

[English](guide.md) · **Français** · [Retour à la page du projet](../README.md)

Les **libellés en gras** correspondent à ce que vous voyez dans l’application.

- [Choisir son installation](#choisir-son-installation)
- [Installer Desktop](#installer-desktop)
- [Ajouter une source locale](#ajouter-une-source-locale)
- [Installer le Hub](#installer-le-hub)
- [Connecter Desktop à son Hub](#connecter-desktop-à-son-hub)
- [Alertes](#alertes)
- [Réglages](#réglages)
- [Sauvegardes et mises à jour](#sauvegardes-et-mises-à-jour)
- [Sécurité](#sécurité)
- [Dépannage](#dépannage)

## Choisir son installation

| Installation        | Ce qu’il faut        | Quand votre ordinateur est éteint                                  |
| ------------------- | -------------------- | ------------------------------------------------------------------ |
| **Zanryo Lite**     | Desktop              | Rien n’est collecté ni envoyé                                      |
| **Lite + synchro**  | Desktop et un Hub    | Le Hub garde ce qu’il a reçu, sans nouvelles mesures locales       |
| **Zanryo Complete** | Desktop et un Hub    | Le Hub continue de collecter et d’alerter                          |

Vous pouvez commencer avec Lite et ajouter un Hub plus tard.

## Installer Desktop

Il n’y a pas encore de version précompilée. Il faut [Bun](https://bun.sh/) 1.4 ou plus récent, Rust 1.90 ou plus récent, et les [prérequis de Tauri 2](https://v2.tauri.app/start/prerequisites/) pour votre système.

```sh
cd app
bun install
bun run tauri dev
```

Windows est la plateforme testée. La version Linux n’a pas encore été validée : son icône de notification n’offre qu’un menu, et la clé du Hub enregistrée peut ne pas survivre à une déconnexion ou à un redémarrage. macOS n’est pas pris en charge.

Au premier lancement, choisissez **Zanryo Lite** ou **Zanryo Complete**. **Passer pour l’instant** permet de décider plus tard.

## Ajouter une source locale

1. Installez la CLI du fournisseur et connectez-vous **dans votre terminal**. Zanryo ne vous connecte pas pour les sources locales.

   | Fournisseur | Connexion                                                          |
   | ----------- | ------------------------------------------------------------------ |
   | Codex       | `codex login`, avec un compte ChatGPT                              |
   | Claude Code | `claude auth login --claudeai`                                     |
   | Antigravity | Lancez `agy` et suivez la connexion Google (versions 1.1.11 à 1.5.19) |
   | Grok Build  | `grok login --device-auth`                                         |

2. Dans Zanryo, ajoutez une source : choisissez le fournisseur, puis **Cet ordinateur**.
3. Utilisez **Vérifier la CLI**. Si elle est introuvable, indiquez le chemin de l’exécutable natif. Vous pouvez aussi indiquer un dossier de profil dédié, en chemin absolu.
4. Nommez la source et ajoutez-la. La première lecture démarre aussitôt.

Vos quotas apparaissent dans **Aperçu**. **Statistiques** montre leur historique, et **Activité** liste les franchissements de seuil et les événements de collecte.

Consultez l’[état de chaque fournisseur](../README.md#providers) : certains collecteurs sont encore expérimentaux.

## Installer le Hub

Le Hub est un service sans interface web. Après cette première installation, vous le gérez depuis Desktop.

### Avec Docker

```sh
cd hub
docker compose up --build -d
docker compose exec hub zanryo-hub key create "mon espace"
```

### Sans Docker

Il faut Go 1.26.8 ou une version compatible.

```sh
cd hub
go build -o bin/zanryo-hub ./cmd/zanryo-hub
./bin/zanryo-hub key create "mon espace"
./bin/zanryo-hub
```

### Votre clé d’accès

- Elle n’est **affichée qu’une seule fois**. Conservez-la en lieu sûr. Le Hub n’en garde que l’empreinte SHA-256.
- Une clé ouvre un espace privé. Les appareils qui utilisent la même clé voient les mêmes sources.
- `zanryo-hub key list` liste vos clés sans les révéler. `zanryo-hub key revoke <id>` bloque une clé et conserve les données de son espace. Avec Docker, faites précéder ces commandes de `docker compose exec hub`.

Par défaut, le Hub écoute sur `127.0.0.1:7007`. Pour y accéder depuis une autre machine, mettez d’abord en place HTTPS ou un tunnel : voir l’[accès distant](deployment/hub.md).

### Principales variables

| Variable        | Valeur par défaut        | Rôle                                                |
| --------------- | ------------------------ | --------------------------------------------------- |
| `HUB_LISTEN`    | `127.0.0.1:7007`         | Adresse d’écoute, sans Docker                       |
| `HUB_HOST_PORT` | `7007`                   | Port publié, avec Docker Compose                    |
| `HUB_DB`        | `./zanryo.db`            | Chemin de la base (`/data/zanryo.db` sous Docker)   |
| `HUB_INTERVAL`  | `15m`                    | Intervalle de collecte par défaut, de 5 min à 24 h  |
| `HUB_TIMEOUT`   | `20s`                    | Délai maximal d’une collecte, de 1 à 60 s           |
| `HUB_RETENTION` | `2160h`                  | Durée de l’historique (90 jours)                    |

Le [guide technique du Hub](../hub/README.md) détaille les autres options.

## Connecter Desktop à son Hub

1. Ouvrez **Hub → Connexion**. Saisissez l’adresse du Hub, par exemple `http://127.0.0.1:7007`, activez la connexion et cliquez sur **Enregistrer**. Le HTTP simple ne fonctionne que vers localhost ou une adresse privée, après avoir accepté l’avertissement.
2. Collez votre clé et cliquez sur **Enregistrer la clé**. Vous pouvez la conserver dans le coffre du système, ou seulement jusqu’à la fermeture de Zanryo.
3. Cliquez sur **Tester la connexion**.

### Laisser le Hub collecter (Complete)

1. Ajoutez une source, choisissez le fournisseur, puis **Mon Hub**.
2. Si sa CLI est absente, laissez le Hub la préparer. Cette installation intégrée couvre Linux x86-64 et demande environ 1,5 Gio d’espace libre pour les quatre CLI. Sur les autres systèmes, fournissez vous-même une CLI compatible.
3. Cliquez sur **Ajouter et connecter le compte**, puis sur **Connecter le fournisseur**.
4. Terminez la connexion officielle dans votre navigateur. Selon le fournisseur, vous saisissez un code d’appareil sur son site, ou vous recopiez dans Zanryo un code à usage unique donné par le navigateur. Pour Codex, votre compte ChatGPT doit autoriser la connexion par code d’appareil.
5. Cliquez sur **Tester la connexion et les quotas**.

Une connexion réussie ne garantit pas que le fournisseur expose vos quotas. La collecte autonome commence après la première mesure valide.

Pour gérer une source, ouvrez-la depuis **Hub → Sources du Hub**. Vous pouvez régler son intervalle (de 5 à 1 440 minutes), reconnecter le compte ou la mettre en pause. La pause arrête sa collecte et ses alertes, et conserve son profil et son historique. Antigravity ne peut pas être reconnecté : mettez la source en pause et créez-en une nouvelle.

### Synchroniser les mesures locales

Dans **Hub → Connexion**, activez **Synchroniser vos relevés locaux**. Desktop envoie alors les nouvelles mesures locales au Hub. L’historique antérieur n’est pas envoyé. Le Hub signale que ces mesures viennent d’un client et ne sont pas vérifiées.

Si le Hub collecte déjà le même compte, liez votre source locale à la sienne au moment de l’ajouter (**Même compte que…**). Le Hub se charge alors des alertes, et vous ne les recevez pas en double.

## Alertes

Zanryo envoie ses alertes vers un **webhook Discord** ou un **bot Telegram**. Ouvrez **Notifications** et choisissez qui les envoie :

- **Cet ordinateur** : pour les mesures locales. Désactivé par défaut, il ne fonctionne que lorsque Zanryo est lancé, même réduit dans la zone de notification.
- **Votre Hub** : pour les mesures de votre espace Hub. Il continue quand votre ordinateur est éteint. Les mêmes réglages se trouvent dans **Hub → Alertes**.

Ensuite :

1. Ajoutez une destination. Pour Discord, créez un webhook dans les paramètres du salon, rubrique Intégrations. Pour Telegram, créez un bot avec BotFather et récupérez l’identifiant du chat ; le bot doit pouvoir y écrire.
2. Choisissez le seuil. Par défaut, 80 % **utilisés**.
3. Pour chaque source, gardez le seuil global, définissez un seuil personnalisé ou coupez ses alertes.
4. Sur cet ordinateur, activez la veille.

**Tester la destination** envoie un vrai message de test. Enregistrer des réglages n’envoie rien.

Si la même destination est configurée à la fois sur cet ordinateur et sur le Hub pour des mesures synchronisées, vérifiez qu’un seul des deux s’en charge.

Les **cartes Discord illustrées** sont facultatives et demandent un Hub qui inclut le moteur de rendu. Choisissez **Carte illustrée Accord** dans les réglages d’alertes du Hub. Les alertes Telegram, les messages de retour sous le seuil et le test de destination ne les utilisent pas. Voir le [guide du moteur de rendu](../hub/renderer/README.md) pour l’installer.

## Réglages

Dans **Réglages**, vous pouvez :

- afficher les quotas en **Barres** ou en **Anneaux** ;
- choisir si la fermeture de la fenêtre garde Zanryo dans la zone de notification ;
- régler l’intervalle de collecte locale (de 5 à 1 440 minutes, 15 par défaut) et le délai maximal (de 1 à 60 secondes, 20 par défaut) ;
- gérer la file de synchronisation vers le Hub ;
- exporter ou importer votre configuration.

Un export ne contient jamais de clé, d’historique ni d’identité. Un import remplace votre configuration après un aperçu : il retire la clé du Hub, les mesures locales, la file et les destinations d’alerte locales, et laisse les sources et le Hub désactivés.

## Sauvegardes et mises à jour

- **Hub :** avant une mise à jour, sauvegardez la base, les profils fournisseurs et le fichier de clé des alertes (`<base>.alerts.key`). Sous Docker, tout se trouve dans le volume `/data`, avec les CLI. Pour une copie cohérente, arrêtez d’abord le service.
- `docker compose down` conserve le volume. `docker compose down -v` **le supprime**.
- Le Hub actuel migre les bases des versions 3 à 9 vers la version 10. Les anciennes versions du Hub ne peuvent plus l’ouvrir ensuite. Les versions 1 et 2 ne sont pas prises en charge.
- **Desktop :** sauvegardez `zanryo-v1.json` avant de revenir à une version plus ancienne. Sous Windows, il se trouve dans `%APPDATA%\fr.kyaemma.zanryo\`, et sous Linux dans `~/.local/share/fr.kyaemma.zanryo/` par défaut.

## Sécurité

- Il n’y a pas de cloud Zanryo. Vos données restent sur votre ordinateur et sur le Hub que vous hébergez.
- Les fichiers de session des fournisseurs ne sont jamais copiés de Desktop vers le Hub. Le code à usage unique de Claude ou d’Antigravity est transmis à la CLI en attente sur le Hub et reste uniquement en mémoire.
- Les identités des comptes sont stockées sous forme d’empreintes ou d’alias, pas d’adresses e-mail.
- Desktop garde la clé du Hub et les destinations d’alerte locales dans le Gestionnaire d’informations d’identification de Windows ou le trousseau du noyau Linux, ou seulement en mémoire si vous le choisissez.
- Toutes les routes de données du Hub exigent votre clé, même en local. Seule `/health` est ouverte.
- Les destinations d’alerte enregistrées sur le Hub via l’application ou l’API sont chiffrées en AES-GCM. Gardez les sauvegardes de la base et de la clé privées et séparées. Les destinations définies par variables d’environnement ne sont pas plus privées que la machine.
- Le Hub **n’intègre pas TLS**. N’exposez jamais son port HTTP en clair sur Internet.

## Dépannage

| Problème                                      | À vérifier                                                                                              |
| --------------------------------------------- | ------------------------------------------------------------------------------------------------------- |
| CLI introuvable                               | Sélectionnez l’exécutable natif. Sous Windows, les raccourcis `.cmd`, `.bat` et `.ps1` sont refusés.    |
| Une mesure est ancienne                       | La dernière collecte a échoué ou la mesure date trop. Ouvrez la source pour voir l’erreur.              |
| Connexion réussie, mais aucun quota           | Le fournisseur ne l’expose peut-être pas. Cela a été observé avec Claude Code et Grok Build.            |
| Le Hub refuse la clé (401)                    | Vérifiez que la clé est complète (elle commence par `zry_`) et non révoquée.                            |
| HTTP refusé                                   | Utilisez HTTPS, ou localhost ou une IP privée en acceptant l’avertissement.                             |
| Alertes reçues en double                      | Liez la source locale à celle du Hub, ou gardez un seul émetteur.                                       |
| Aucune alerte quand le PC est éteint          | Seul le Hub peut en envoyer, pour les mesures qu’il collecte lui-même.                                  |
