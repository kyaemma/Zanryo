# Guide d’utilisation de Zanryo

[Documentation](../README.md) · [English](../en/guide.md) · **Français** · [Retour à la page du projet](../../README.md)

L’interface existe en français et en anglais. Elle suit la langue du système ; changez-la dans **Réglages → Langue**. Les **libellés en gras** correspondent à ce que vous voyez dans l’application en français.

- [Choisir son installation](#choisir-son-installation)
- [Installer Desktop](#installer-desktop)
- [Ajouter une source sur cet ordinateur](#ajouter-une-source-sur-cet-ordinateur)
- [Installer le Hub](#installer-le-hub)
- [Connecter Desktop à son Hub](#connecter-desktop-à-son-hub)
- [Ajouter une source au Hub](#ajouter-une-source-au-hub)
- [Supprimer une source](#supprimer-une-source)
- [Alertes](#alertes)
- [Réglages](#réglages)
- [Sauvegardes et mises à jour](#sauvegardes-et-mises-à-jour)
- [Sécurité](#sécurité)
- [Dépannage](#dépannage)

## Choisir son installation

| Installation               | Ce qu’il faut       | Quand votre ordinateur est éteint                                  |
| -------------------------- | ------------------- | ------------------------------------------------------------------ |
| **Zanryo Lite**            | Desktop             | Rien n’est collecté ni envoyé                                      |
| **Lite + synchronisation** | Desktop et un Hub   | Le Hub garde ce qu’il a reçu, sans nouvelle mesure locale          |
| **Zanryo Complete**        | Desktop et un Hub   | Le Hub continue de collecter et d’alerter                          |

Vous pouvez commencer avec Lite et ajouter un Hub plus tard.

## Installer Desktop

Pour construire depuis les sources, il faut [Bun](https://bun.sh/) 1.4 ou plus récent, Rust 1.90 ou plus récent, et les [prérequis Tauri 2](https://v2.tauri.app/start/prerequisites/) de votre système.

```sh
cd app
bun install
bun run tauri dev
```

Pour construire l’installeur Windows GPUI et le paquet Desktop, suivez le [guide de construction de l’installeur](../../installer/README.md#build).

Windows est la plateforme Desktop testée. Linux implémente une mini-fenêtre via StatusNotifierItem, avec un repli vers le menu seul lorsqu’aucun hôte compatible n’est disponible. Cela ne garantit pas le fonctionnement dans tous les environnements de bureau ou sous toutes les configurations Wayland. Sous Linux, la mémorisation nécessite un service Secret Service de bureau déverrouillé, avec une collection par défaut persistante, par exemple GNOME Keyring ou KWallet. macOS n’est pas pris en charge.

Au premier lancement, choisissez **Zanryo Lite** ou **Zanryo Complete**, ou **Passer pour l’instant** pour décider plus tard.

## Ajouter une source sur cet ordinateur

1. Installez la CLI du fournisseur et connectez-vous **dans votre terminal**. Zanryo ne vous connecte pas pour les sources locales.

   | Fournisseur | Connexion                                                                  |
   | ----------- | -------------------------------------------------------------------------- |
   | Codex       | `codex login`, avec un compte ChatGPT                                      |
   | Claude Code | `claude auth login --claudeai`                                             |
   | Antigravity | Lancez `agy` et suivez la connexion Google (versions 1.1.11 à 1.5.19)      |
   | Grok Build  | `grok login --device-auth`                                                 |

2. Ouvrez **Sources → Cet ordinateur**, puis **Ajouter une source**, et choisissez le fournisseur. Zanryo cherche sa CLI tout de suite (**CLI trouvée** ou **CLI absente**).
3. Si la CLI est introuvable, ouvrez **Options avancées** et indiquez le chemin de l’exécutable natif. Vous pouvez aussi choisir un dossier de profil dédié, en chemin absolu.
4. Cliquez sur **Ajouter et lire mes quotas**. La première lecture part tout de suite.

Vos quotas apparaissent dans l’**Aperçu**, avec ceux du Hub : un petit écusson sur chaque logo indique où la source est lue (ce PC ou le Hub). **Statistiques** montre leur historique, et **Activité** liste les seuils d’alerte et les événements de collecte.

Seules certaines fenêtres vous intéressent (par exemple celle de 5 heures) ? Le bouton œil d’une carte choisit les fenêtres qu’elle affiche, ici et dans la zone de notification. La collecte et les alertes n’en sont pas affectées.

## Installer le Hub

Le Hub s’exécute nativement sous Linux ou dans un conteneur Linux. Après cette première installation, vous le gérez depuis Desktop.

### Avec Docker

```sh
cd hub
docker compose up --build -d
docker compose exec hub zanryo-hub key create "mon espace"
```

### Sans Docker

Sous Linux, utilisez Go 1.26.8 ou une version compatible.

```sh
cd hub
go build -o bin/zanryo-hub ./cmd/zanryo-hub
./bin/zanryo-hub key create "mon espace"
./bin/zanryo-hub
```

### Votre clé d’accès

- Elle n’est **affichée qu’une fois**. Rangez-la en lieu sûr. Le Hub n’en garde que l’empreinte SHA-256.
- Une clé ouvre un espace privé. Les appareils qui utilisent la même clé voient les mêmes sources.
- `zanryo-hub key list` liste vos clés sans les révéler. `zanryo-hub key revoke <id>` bloque une clé et conserve les données de son espace. Avec Docker, préfixez ces commandes par `docker compose exec hub`.

Le Hub écoute sur `127.0.0.1:7007` par défaut. Pour le joindre depuis une autre machine, mettez d’abord en place HTTPS ou un tunnel : voir l’[accès distant](hub-deployment.md).

### Principales variables

| Variable        | Par défaut       | Rôle                                                  |
| --------------- | ---------------- | ----------------------------------------------------- |
| `HUB_LISTEN`    | `127.0.0.1:7007` | Adresse d’écoute, sans Docker                         |
| `HUB_HOST_PORT` | `7007`           | Port publié, avec Docker Compose                      |
| `HUB_DB`        | `./zanryo.db`    | Chemin de la base (`/data/zanryo.db` dans Docker)     |
| `HUB_INTERVAL`  | `15m`            | Intervalle de collecte par défaut, de 5 min à 24 h    |
| `HUB_TIMEOUT`   | `20s`            | Délai maximal d’une collecte, de 1 à 60 s             |
| `HUB_RETENTION` | `2160h`          | Durée de conservation de l’historique (90 jours)      |

Le [guide du Hub](../../hub/README.md) détaille les autres options.

## Connecter Desktop à son Hub

1. Ouvrez **Hub → Connexion**. Saisissez l’adresse du Hub et enregistrez. Une adresse nue est complétée pour vous : `192.168.1.10:7007` devient `http://192.168.1.10:7007`, et un nom public reçoit `https://`. Le HTTP simple ne fonctionne que vers localhost ou une adresse privée, une fois cochée la case **J’accepte d’utiliser HTTP sur mon réseau local**.
2. Collez votre clé et cliquez sur **Enregistrer la clé**. Vous pouvez la garder dans le coffre du système, ou seulement jusqu’à la fermeture de Zanryo.
3. Cliquez sur **Tester la connexion**.

Dès que le Hub répond, la page **Hub** s’ouvre sur ses alertes, et vos sources du Hub se trouvent dans **Sources → Mon Hub**.

### Synchroniser les mesures locales

Dans **Hub → Connexion**, activez **Envoyer mes futures mesures locales au Hub**. Desktop envoie alors ses nouvelles mesures locales au Hub. L’historique antérieur n’est pas envoyé. Le Hub marque ces mesures comme rapportées par un client et non vérifiées.

Les mesures que cet ordinateur envoie ne s’affichent jamais en double : ses cartes locales suffisent. Celles envoyées par **un autre** ordinateur (un autre PC, ou une ancienne installation) restent masquées tant que vous n’activez pas **Afficher les relevés de mes autres ordinateurs**, au même endroit.

Si le Hub collecte déjà le même compte, liez votre source locale à la sienne au moment de l’ajouter (**Ce compte est-il déjà suivi par le Hub ?**). Le Hub se charge alors des alertes, et vous ne les recevez pas deux fois.

## Ajouter une source au Hub

C’est Zanryo Complete : le Hub garde sa propre CLI et sa propre session pour le compte, et collecte même ordinateur éteint.

1. Ouvrez **Sources → Mon Hub**, choisissez le fournisseur et cliquez sur **Ajouter**. La carte de la nouvelle source se place en haut de la liste et suit chaque étape.
2. Si la CLI du fournisseur n’est pas encore sur le Hub, le Hub installe la version officielle et la vérifie. Cette installation intégrée couvre Linux x86-64 et demande environ 1,5 Gio d’espace libre pour les quatre CLI. Sur les autres architectures Linux, fournissez vous-même une CLI compatible.
3. Connectez le compte :
   - **Codex et Grok Build** affichent un code. Copiez-le, cliquez sur **Ouvrir** pour rejoindre la page du fournisseur et saisissez-y le code. Pour Codex, votre compte ChatGPT doit autoriser la connexion par code d’appareil.
   - **Claude Code et Antigravity** ouvrent la page du fournisseur dans votre navigateur, puis vous donnent un code à usage unique : collez-le dans la carte et cliquez sur **Valider**.
4. Une fois le compte autorisé, le Hub tente automatiquement une première lecture des quotas. Quand cette lecture réussit, la carte remplit ses jauges et passe **En direct**. Le Hub collecte ensuite seul, toutes les 15 minutes par défaut.

Une connexion réussie ne garantit pas la disponibilité des quotas. Si le fournisseur n’a renvoyé aucun quota, la carte le dit et propose **Lire les quotas** pour réessayer ; la collecte autonome nécessite une première mesure valide.

Pour Antigravity, le Hub accepte actuellement les versions CLI 1.1.11 à 1.5.2 et prépare la version 1.5.2. Desktop accepte les versions locales jusqu’à 1.5.19 ; ces limites sont différentes.

Pour gérer une source ensuite, cliquez sur **Gérer** à côté d’elle dans **Sources → Mon Hub**. Vous pouvez régler son intervalle (de 5 à 1 440 minutes), reconnecter le compte ou la mettre en pause. La pause arrête sa collecte et ses alertes, et conserve son profil et son historique. Antigravity ne peut pas être reconnecté : mettez la source en pause et ajoutez-en une nouvelle.

Une source qui avait déjà des mesures garde son dernier état pendant que le Hub relance chaque minute une lecture en échec. Elle ne passe en **Données anciennes** que si rien ne revient en cinq minutes.

## Supprimer une source

Chaque carte de l’**Aperçu** et chaque ligne de **Sources** a un bouton de suppression, avec une confirmation qui dit ce qui part :

- **Une source de cet ordinateur** n’est plus lue. Votre session fournisseur n’est pas touchée.
- **Une source du Hub** : le Hub arrête de la collecter, efface son historique et la session fournisseur qu’il gardait. Pour la suivre à nouveau, il faut reconnecter le compte.
- **Les relevés d’un autre ordinateur** sont effacés du Hub. Si cet ordinateur les envoie encore, ils reviennent : coupez d’abord l’envoi là-bas.

## Alertes

Zanryo envoie les alertes vers un **webhook Discord** ou un **bot Telegram**. Ouvrez **Notifications** et choisissez qui les envoie :

- **Cet ordinateur** : pour les mesures locales. Désactivé par défaut, il ne fonctionne que pendant que Zanryo tourne, y compris depuis la zone de notification.
- **Votre Hub** : pour les mesures de votre espace Hub. Il continue de fonctionner ordinateur éteint. Les mêmes réglages se trouvent dans **Hub → Alertes**.

Ensuite :

1. Ajoutez une destination. Pour Discord, créez un webhook dans les paramètres du salon, rubrique Intégrations. Pour Telegram, créez un bot avec BotFather et récupérez l’identifiant du chat ; le bot doit pouvoir y écrire.
2. Choisissez le seuil. Par défaut, 80 % **utilisés**.
3. Pour chaque source, gardez le seuil global, réglez-en un propre ou coupez ses alertes.
4. Sur cet ordinateur, activez la veille.

**Tester la destination** envoie un vrai message de test. Enregistrer des réglages n’envoie jamais rien.

Si la même destination est configurée à la fois sur cet ordinateur et sur le Hub pour des mesures synchronisées, vérifiez qu’un seul des deux s’en charge.

Les **cartes illustrées Discord** sont facultatives et demandent un Hub qui inclut le moteur de rendu. Choisissez **Carte illustrée Accord** dans les réglages d’alertes du Hub. Les alertes Telegram, les messages de rétablissement et le test de destination n’utilisent pas ces cartes. Voir le [guide du moteur de rendu](hub-deployment.md#cartes-illustrées-discord) pour l’installer.

## Réglages

Les **Réglages** tiennent sur un écran :

- **Langue** : Auto (suit le système), Français ou English.
- **Jauges** : barres ou anneaux, partout dans Zanryo.
- Fermer la fenêtre garde ou non Zanryo dans la zone de notification.
- **Lire les quotas toutes les** 5 à 1 440 minutes (15 par défaut), et abandonner une lecture après 1 à 60 secondes (20 par défaut), pour les sources de cet ordinateur.
- **Exporter** et **Importer…** votre configuration.

**Exporter** écrit un fichier `zanryo-config-<date>.json` dans votre dossier Téléchargements. Un bloc **Dernier export** montre ensuite le fichier et son dossier, avec **Afficher dans le dossier** et un bouton pour copier son chemin. Un export ne contient jamais de clé, d’historique ni d’identité.

**Importer…** affiche un résumé avant de remplacer quoi que ce soit. L’import retire la clé du Hub, les mesures locales, la file d’envoi et les destinations d’alerte locales, et laisse les sources et le Hub désactivés.

Quand des mesures locales attendent d’être envoyées à un Hub injoignable, un court avis apparaît en haut des Réglages, avec un bouton pour les abandonner. Elles restent dans l’historique de cet ordinateur.

## Sauvegardes et mises à jour

- **Hub :** avant une mise à jour, sauvegardez la base, les profils fournisseurs et le fichier de clé des alertes (`<base>.alerts.key`). Avec Docker, tout est dans le volume `/data`, avec les CLI. Pour une copie cohérente, arrêtez d’abord le service.
- `docker compose down` garde le volume. `docker compose down -v` **le supprime**.
- Le Hub actuel migre les bases des versions 3 à 9 vers la version 10. Les anciennes versions du Hub ne peuvent plus l’ouvrir ensuite. Les versions 1 et 2 ne sont pas prises en charge.
- **Desktop :** sauvegardez `zanryo-v1.json` avant de revenir à une version antérieure. Sous Windows, il se trouve dans `%APPDATA%\fr.kyaemma.zanryo\`, et sous Linux dans `~/.local/share/fr.kyaemma.zanryo/` par défaut.

## Sécurité

- Il n’y a pas de cloud Zanryo. Vos données restent sur votre ordinateur et sur le Hub que vous hébergez.
- Les fichiers de session des fournisseurs ne sont jamais copiés de Desktop vers le Hub. Le code navigateur à usage unique de Claude ou Antigravity est transmis à la CLI qui attend sur le Hub et gardé en mémoire seulement.
- Les identités de compte sont conservées sous forme d’empreintes ou d’alias, jamais d’adresses e-mail.
- Desktop garde votre clé Hub et vos destinations d’alerte locales mémorisées dans le Gestionnaire d’identification Windows ou la collection persistante par défaut du service Secret Service de bureau sous Linux. Si le coffre Linux est absent ou verrouillé, configurez-le ou déverrouillez-le avant de réessayer. Vous pouvez aussi désactiver la mémorisation pour garder la valeur en mémoire jusqu’à la fermeture de Desktop. Les entrées des anciennes versions Linux restent accessibles tant qu’elles figurent dans le trousseau du noyau. Enregistrez-les de nouveau dans le coffre persistant avant un redémarrage.
- Toutes les routes de données du Hub exigent votre clé, même sur localhost. Seul `/health` est ouvert.
- Les destinations d’alerte enregistrées sur le Hub par l’application ou l’API sont chiffrées en AES-GCM. Gardez les sauvegardes de la base et de la clé privées et séparées. Les destinations définies par variables d’environnement ne sont pas plus privées que l’hôte.
- Le Hub n’a **pas de TLS intégré**. N’exposez jamais son port HTTP brut sur Internet.

## Dépannage

| Problème                                   | À vérifier                                                                                                  |
| ------------------------------------------ | ----------------------------------------------------------------------------------------------------------- |
| La CLI est introuvable                     | Choisissez l’exécutable natif. Sous Windows, les raccourcis `.cmd`, `.bat` et `.ps1` sont refusés.         |
| Une source affiche **Données anciennes**   | Source locale : lecture en échec, source désactivée, reset dépassé ou mesure âgée de plus de deux intervalles de collecte. Les sources gérées par le Hub réessaient pendant cinq minutes avant de devenir anciennes. Ouvrez la source pour voir l’erreur. |
| La connexion marche mais aucun quota       | Le fournisseur ne l’expose peut-être pas pour ce compte. Cliquez sur **Lire les quotas** dans la carte pour réessayer. |
| Le Hub refuse la clé (401)                 | Vérifiez que la clé est complète (elle commence par `zry_`) et non révoquée.                                |
| Le HTTP est refusé                         | Utilisez HTTPS, ou localhost ou une adresse IP privée avec l’avertissement accepté.                         |
| Des sources inconnues apparaissent         | Elles viennent d’un autre ordinateur synchronisé avec votre Hub. Désactivez **Afficher les relevés de mes autres ordinateurs**, ou supprimez-les. |
| Les alertes arrivent en double             | Liez la source locale à sa source du Hub, ou gardez un seul expéditeur.                                     |
| Pas d’alerte quand le PC est éteint        | Seul le Hub peut les envoyer, pour les mesures qu’il collecte lui-même.                                     |
