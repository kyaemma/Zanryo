# Remote access to the Hub

[Documentation](../README.md) · **English** · [Français](../fr/hub-deployment.md) · [User guide](guide.md#install-the-hub)

The Hub uses HTTP on port 7007 by default. Every data route requires a Bearer key. Keep `127.0.0.1:7007` for local access. On a LAN, `HUB_LISTEN=0.0.0.0:7007` or an explicit LAN address works, but plain HTTP exposes the key on the network: prefer a tunnel or HTTPS. Compose publishes the port on `127.0.0.1` by default. Never expose the plain HTTP port to the internet.

On a VPS, put an HTTPS reverse proxy on the host and keep the Hub on `127.0.0.1:7007`. The proxy must forward `Authorization` without logging it, protect its logs and terminate TLS with a valid certificate. Restrict network access as appropriate. These examples do not install or configure a proxy automatically.

## Nginx

After configuring DNS and a valid certificate for `hub.example.org`:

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

Caddy can manage HTTPS when DNS, firewall rules and access to the required ports are configured. If the proxy runs in another container, its `localhost` means that container: use a private network address and the effective internal port, or appropriate access to the host. Keep the Hub private.

## GoProxify

[GoProxify](https://github.com/Vincamok/goproxify) is optional. The existing integration example targets its **0.x preview**. Its [Agent discovers containers through labels](https://github.com/Vincamok/goproxify/blob/main/docs/labels.md); the Agent and gateway must already be configured. An example `hub/compose.goproxify.yaml` to combine with the Hub's `compose.yaml`:

```yaml
services:
  hub:
    labels:
      goproxify.enable: "true"
      goproxify.host: "hub.example.org"
      goproxify.port: "${HUB_CONTAINER_PORT:-7007}"
      goproxify.tls: "true"
```

From `hub/`, inspect the resulting configuration. Start it only once the network and proxy are ready:

```sh
docker compose -f compose.yaml -f compose.goproxify.yaml config
docker compose -f compose.yaml -f compose.goproxify.yaml up -d
```

Replace `hub.example.org` with your DNS name. `goproxify.port` is the container's **internal port**, not the host port: it follows `HUB_CONTAINER_PORT`, like `HUB_LISTEN` in the Hub Compose file. The published host port stays bound to `127.0.0.1` by default. The gateway must reach the container's private address on that port, for example through a suitable shared Docker network; labels do not create that network. Configure DNS, a valid certificate and TLS termination separately: the TLS label does not replace these prerequisites.

The proxy must forward `Authorization` without logging it. The Hub still requires its Bearer key. Never place keys in labels or URLs. The Hub remains a standard HTTP backend, with no GoProxify SDK or `docker.sock` mount. Discovery, networking and header forwarding with GoProxify **have not been validated by the recorded tests**; check them against the version you install.

References: [Nginx reverse proxy](https://docs.nginx.com/nginx/admin-guide/web-server/reverse-proxy/), [Caddy reverse proxy](https://caddyserver.com/docs/quick-starts/reverse-proxy).

## Illustrated Discord cards

The default Hub image sends text alerts and needs no Node runtime. For optional Accord cards, build the renderer image from the repository root:

```sh
docker build --target image -t zanryo-hub:accord hub/
```

To use that target with the existing Compose service, create a local `hub/compose.accord.yaml`:

```yaml
services:
  hub:
    build:
      context: .
      target: image
```

From `hub/`, inspect and apply the configuration:

```sh
docker compose -f compose.yaml -f compose.accord.yaml config
docker compose -f compose.yaml -f compose.accord.yaml up --build -d
```

Keep the same Compose project and data volume when recreating the service. Follow the [backup instructions](guide.md#backups-and-updates) before an update. In Desktop, choose **Illustrated Accord card** in **Hub → Alerts**. The choice is per private space. Telegram and recovery messages remain text; **Test destination** sends its fixed test message, not an automatic Accord card. Unsupported providers or rendering failures fall back to text before sending.

For a native installation, use Node 24. From `hub/renderer/`:

```sh
npm ci
npm run build
npm prune --omit=dev
```

Set `HUB_ALERT_RENDERER` to the absolute path of `renderer/dist/runtime.js`, and optionally `HUB_ALERT_NODE` to the absolute Node executable. Keep `dist`, `node_modules`, `package.json`, asset notices and font licenses together. Install dependencies for the target architecture and libc; do not copy native modules from another platform. Recorded image validation covers Debian amd64; Arm64 remains to qualify.

The [renderer reference](../../hub/renderer/README.md) and [notification API](../hub-notifications-api.md) remain in French for now. They contain reproduction tools, detailed limits and historical results.
