# Accès distant au Hub

[Documentation](../README.md) · [English](../en/hub-deployment.md) · **Français** · [Guide utilisateur](guide.md#installer-le-hub)

Le Hub utilise HTTP et le port 7007 par défaut ; toutes les routes de données exigent une clé Bearer. En local, conserver `127.0.0.1:7007`. Sur un LAN, `HUB_LISTEN=0.0.0.0:7007` ou une adresse LAN explicite fonctionne mais HTTP en clair expose la clé sur le réseau : préférer un tunnel ou HTTPS. Avec Compose, les ports publiés restent liés à `127.0.0.1` par défaut. Ne publiez pas le port HTTP brut sur Internet.

Pour un VPS, placer un reverse proxy HTTPS sur l'hôte, et conserver le Hub sur `127.0.0.1:7007`. Le proxy doit transmettre `Authorization`, ne pas consigner cette valeur, protéger ses propres journaux et terminer TLS avec un certificat valide. Limiter l'accès réseau selon le contexte. Ces exemples ne déploient ni ne configurent automatiquement un proxy.

## Nginx

Après configuration de DNS et d'un certificat valide pour `hub.example.org` :

```nginx
server {
    listen 443 ssl;
    server_name hub.example.org;
    ssl_certificate /etc/letsencrypt/live/hub.example.org/fullchain.pem;
    ssl_certificate_key /etc/letsencrypt/live/hub.example.org/privkey.pem;
    location / {
        proxy_pass http://127.0.0.1:7007;
        proxy_set_header Host $host;
        proxy_set_header Authorization $http_authorization;
    }
}
```

## Caddy

```caddyfile
hub.example.org {
    reverse_proxy 127.0.0.1:7007
}
```

Caddy peut gérer HTTPS lorsque DNS, pare-feu et accès aux ports requis sont configurés. Si le proxy lui-même tourne dans un autre conteneur, son `localhost` désigne ce conteneur : utiliser une adresse réseau privée et le port interne effectif, ou un accès approprié à l'hôte ; ne pas exposer le Hub publiquement.

## GoProxify

[GoProxify](https://github.com/Vincamok/goproxify) est facultatif ; l’exemple d’intégration existant cible sa **préversion 0.x**. Son [Agent découvre les conteneurs par labels](https://github.com/Vincamok/goproxify/blob/main/docs/labels.md) ; l'Agent et la passerelle doivent déjà être configurés. Voici un exemple de fichier `hub/compose.goproxify.yaml` à associer au `compose.yaml` du Hub :

```yaml
services:
  hub:
    labels:
      goproxify.enable: "true"
      goproxify.host: "hub.example.org"
      goproxify.port: "${HUB_CONTAINER_PORT:-7007}"
      goproxify.tls: "true"
```

Depuis `hub/`, vérifier la configuration obtenue puis, lorsque le réseau et le proxy sont prêts, démarrer avec :

```sh
docker compose -f compose.yaml -f compose.goproxify.yaml config
docker compose -f compose.yaml -f compose.goproxify.yaml up -d
```

Remplacer `hub.example.org` par le nom DNS voulu. `goproxify.port` désigne le **port interne** du conteneur, et non le port hôte : il suit ici `HUB_CONTAINER_PORT`, comme `HUB_LISTEN` dans le Compose du Hub. Le port publié sur l'hôte reste lié à `127.0.0.1` par défaut. La passerelle doit pouvoir joindre l'adresse privée détectée du conteneur sur ce port, par exemple via un réseau Docker partagé approprié ; ces labels ne créent pas ce réseau. Configurer séparément DNS, certificat valide et terminaison TLS dans GoProxify : le label TLS ne remplace pas ces prérequis.

Le proxy doit transmettre l'en-tête `Authorization` sans le journaliser ; le Hub exige toujours sa clé Bearer. Ne placer aucune clé dans les labels ou les URL. Le Hub reste un backend HTTP standard : aucun SDK GoProxify, aucun `docker.sock` monté dans Zanryo. La découverte, le réseau et la transmission de l'en-tête avec GoProxify **ne sont pas couverts par les validations consignées** ; vérifier ces points avec la version réellement installée avant utilisation.

Références : [Nginx reverse proxy](https://docs.nginx.com/nginx/admin-guide/web-server/reverse-proxy/), [Caddy reverse proxy](https://caddyserver.com/docs/quick-starts/reverse-proxy).

## Cartes illustrées Discord

L’image Hub par défaut envoie des alertes texte et n’a pas besoin de Node. Pour les cartes Accord facultatives, construire l’image avec le moteur de rendu depuis la racine du dépôt :

```sh
docker build --target image -t zanryo-hub:accord hub/
```

Pour utiliser cette cible avec le service Compose existant, créer un fichier local `hub/compose.accord.yaml` :

```yaml
services:
  hub:
    build:
      context: .
      target: image
```

Depuis `hub/`, vérifier puis appliquer la configuration :

```sh
docker compose -f compose.yaml -f compose.accord.yaml config
docker compose -f compose.yaml -f compose.accord.yaml up --build -d
```

Conserver le même projet Compose et son volume de données lors de la recréation du service. Suivre les [consignes de sauvegarde](guide.md#sauvegardes-et-mises-à-jour) avant une mise à jour. Dans Desktop, choisir **Carte illustrée Accord** dans **Hub → Alertes**. Ce choix est propre à chaque espace privé. Telegram et les messages de rétablissement restent en texte ; **Tester la destination** envoie son message fixe, pas une carte Accord automatique. Un fournisseur non pris en charge ou un échec de rendu entraîne un repli texte avant l’envoi.

Pour une installation native, utiliser Node 24. Depuis `hub/renderer/` :

```sh
npm ci
npm run build
npm prune --omit=dev
```

Définir `HUB_ALERT_RENDERER` avec le chemin absolu de `renderer/dist/runtime.js`, et éventuellement `HUB_ALERT_NODE` avec celui de l’exécutable Node. Conserver ensemble `dist`, `node_modules`, `package.json`, les notices des assets et les licences des polices. Installer les dépendances pour l’architecture et la libc cibles ; ne pas copier les modules natifs d’une autre plateforme. La validation d’image consignée couvre Debian amd64 ; Arm64 reste à qualifier.

La [référence du renderer](../../hub/renderer/README.md) et l’[API des notifications](../hub-notifications-api.md) restent en français pour le moment. Elles contiennent les outils de reproduction, les limites détaillées et les résultats historiques.
