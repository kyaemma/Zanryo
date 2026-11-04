FROM golang:1.26.8-alpine AS build
WORKDIR /src
COPY go.mod go.sum ./
RUN go mod download
COPY cmd ./cmd
COPY internal ./internal
RUN CGO_ENABLED=0 go build -trimpath -o /zanryo-hub ./cmd/zanryo-hub

# Default standalone Hub: no Node dependency, automatic alerts remain text by default.
FROM alpine:3.22 AS text
RUN apk add --no-cache ca-certificates && addgroup -S hub && adduser -S -G hub hub && mkdir /data && chown hub:hub /data
COPY --from=build /zanryo-hub /usr/local/bin/zanryo-hub
USER hub
ENV HUB_DB=/data/zanryo.db
EXPOSE 7007
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 CMD ["zanryo-hub", "healthcheck"]
ENTRYPOINT ["zanryo-hub"]

# Install native resvg for the target architecture and musl, never copy host node_modules.
FROM node:24-alpine3.22 AS renderer-build
WORKDIR /renderer
COPY renderer/package.json renderer/package-lock.json ./
RUN npm ci
COPY renderer/ ./
RUN npm run build && npm prune --omit=dev

# Opt-in packaging: docker build --target image -t zanryo-hub:accord hub/
FROM node:24-alpine3.22 AS image
RUN apk add --no-cache ca-certificates && addgroup -S hub && adduser -S -G hub hub && mkdir /data && chown hub:hub /data
COPY --from=build /zanryo-hub /usr/local/bin/zanryo-hub
WORKDIR /opt/zanryo-renderer
COPY --from=renderer-build /renderer/package.json /renderer/package-lock.json ./
COPY --from=renderer-build /renderer/dist ./dist
COPY --from=renderer-build /renderer/node_modules ./node_modules
COPY renderer/assets/README.md ./ASSETS.md
COPY renderer/assets/providers/README.md ./PROVIDERS.md
COPY renderer/README.md ./README.md
USER hub
ENV HUB_DB=/data/zanryo.db HUB_ALERT_NODE=/usr/local/bin/node HUB_ALERT_RENDERER=/opt/zanryo-renderer/dist/runtime.js
EXPOSE 7007
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 CMD ["zanryo-hub", "healthcheck"]
ENTRYPOINT ["zanryo-hub"]

FROM text AS final
