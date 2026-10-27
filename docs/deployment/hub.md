# Accès distant au Hub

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

[GoProxify](https://github.com/Vincamok/goproxify) est facultatif et annoncé en **préversion 0.x**. Configurer une route HTTPS standard vers le backend HTTP privé `127.0.0.1:7007` si le proxy tourne sur l'hôte, ou vers l'adresse privée du Hub et son port interne si les conteneurs partagent un réseau. Il n'y a ni SDK ni dépendance GoProxify dans Zanryo, et aucun `docker.sock` n'est monté dans le Hub. Utiliser la [documentation de GoProxify](https://github.com/Vincamok/goproxify/blob/main/docs/labels.md) correspondant à sa version si son mode de découverte est choisi ; adapter le port à `HUB_CONTAINER_PORT`. Ne pas placer la clé dans les labels ou URL.

Références : [Nginx reverse proxy](https://docs.nginx.com/nginx/admin-guide/web-server/reverse-proxy/), [Caddy reverse proxy](https://caddyserver.com/docs/quick-starts/reverse-proxy).
