FROM node:22-alpine AS web
WORKDIR /app/web
COPY web/package*.json ./
RUN npm ci
COPY web/ ./
RUN npm run build

FROM rust:1.91.1-alpine AS builder
RUN apk add --no-cache musl-dev gcc g++ make
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY rust/ rust/
COPY internal/auth/schema/ internal/auth/schema/
ARG VERSION=dev
ARG TARGETARCH
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,id=auth-rust-${TARGETARCH},target=/src/target \
    AUTH_BUILD_VERSION="$VERSION" cargo build --locked --release --workspace \
    && cp target/release/auth-server target/release/authctl target/release/auth-deploy-agent /usr/local/bin/

FROM docker:28-cli AS agent
ARG VERSION=dev
LABEL org.opencontainers.image.version=$VERSION io.authcenter.runtime="rust" io.authcenter.component="deploy-agent" io.authcenter.schema-version="4"
COPY --from=builder /usr/local/bin/auth-deploy-agent /usr/local/bin/auth-deploy-agent
COPY --from=builder /usr/local/bin/authctl /usr/local/bin/authctl
WORKDIR /deployment
HEALTHCHECK --interval=3s --timeout=5s --start-period=10s --retries=10 CMD ["/usr/local/bin/auth-deploy-agent", "--healthcheck"]
ENTRYPOINT ["/usr/local/bin/auth-deploy-agent"]

FROM alpine:3.22 AS server
ARG VERSION=dev
LABEL org.opencontainers.image.version=$VERSION \
      io.authcenter.runtime="rust" \
      io.authcenter.component="auth-server" \
      io.authcenter.schema-version="4"
RUN apk add --no-cache ca-certificates \
    && addgroup -S -g 10001 auth && adduser -S -D -H -u 10001 -G auth auth \
    && mkdir /data && chown auth:auth /data && chmod 700 /data
WORKDIR /app
COPY --from=builder /usr/local/bin/auth-server /app/auth-server
COPY --from=builder /usr/local/bin/authctl /app/authctl
COPY --from=web /app/web/dist /app/web/dist
USER 10001:10001
ENV AUTH_ADDR=0.0.0.0:8080 AUTH_DATA_DIR=/data AUTH_WEB_DIR=/app/web/dist AUTH_PUBLIC_URL=http://127.0.0.1:8080
EXPOSE 8080
VOLUME ["/data"]
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
    CMD ["wget", "-q", "-T", "3", "-O", "/dev/null", "http://127.0.0.1:8080/healthz"]
ENTRYPOINT ["/app/auth-server"]
CMD ["--serve"]
