FROM golang:1.26.8-alpine AS build
WORKDIR /src
COPY go.mod go.sum ./
RUN go mod download
COPY cmd ./cmd
COPY internal ./internal
RUN CGO_ENABLED=0 go build -trimpath -o /zanryo-hub ./cmd/zanryo-hub

# Antigravity and Claude use the Linux glibc loader. Keep the old Alpine
# hub UID/GID to preserve access to an existing named data volume.
FROM debian:bookworm-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates libstdc++6 \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --system --gid 101 hub \
    && useradd --system --uid 100 --gid hub --create-home --shell /usr/sbin/nologin hub \
    && install -d -m 0700 -o hub -g hub /data
COPY --from=build /zanryo-hub /usr/local/bin/zanryo-hub
ENV HUB_DB=/data/zanryo.db HUB_PROVIDER_TOOLS_DIR=/data/provider-tools
EXPOSE 7007
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 CMD ["zanryo-hub", "healthcheck"]
ENTRYPOINT ["zanryo-hub"]

# Default standalone Hub: no Node dependency, automatic alerts remain text by default.
FROM runtime AS text
USER hub

# Install native resvg for the target architecture and glibc.
FROM node:24-bookworm-slim AS renderer-build
WORKDIR /renderer
COPY renderer/package.json renderer/package-lock.json ./
RUN npm ci
COPY renderer/ ./
RUN npm run build && npm prune --omit=dev

# Opt-in packaging: docker build --target image -t zanryo-hub:accord hub/
FROM runtime AS image
COPY --from=renderer-build /usr/local/bin/node /usr/local/bin/node
WORKDIR /opt/zanryo-renderer
COPY --from=renderer-build /renderer/package.json /renderer/package-lock.json ./
COPY --from=renderer-build /renderer/dist ./dist
COPY --from=renderer-build /renderer/node_modules ./node_modules
COPY renderer/assets/README.md ./ASSETS.md
COPY renderer/assets/providers/README.md ./PROVIDERS.md
COPY renderer/README.md ./README.md
USER hub
ENV HUB_ALERT_NODE=/usr/local/bin/node HUB_ALERT_RENDERER=/opt/zanryo-renderer/dist/runtime.js

FROM text AS final
