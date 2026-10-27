FROM golang:1.26.8-alpine AS build
WORKDIR /src
COPY go.mod go.sum ./
RUN go mod download
COPY cmd ./cmd
COPY internal ./internal
RUN CGO_ENABLED=0 go build -trimpath -o /zanryo-hub ./cmd/zanryo-hub

FROM alpine:3.22
RUN apk add --no-cache ca-certificates && addgroup -S hub && adduser -S -G hub hub && mkdir /data && chown hub:hub /data
COPY --from=build /zanryo-hub /usr/local/bin/zanryo-hub
USER hub
ENV HUB_DB=/data/zanryo.db
EXPOSE 7007
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 CMD ["zanryo-hub", "healthcheck"]
ENTRYPOINT ["zanryo-hub"]
