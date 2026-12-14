# syntax=docker/dockerfile:1
FROM --platform=$BUILDPLATFORM node:24-bookworm-slim AS web
WORKDIR /src/frontend
COPY frontend/package*.json ./
RUN npm ci
COPY frontend/ ./
RUN npm run build

FROM rust:1-bookworm AS build
WORKDIR /src/backend
ENV OPENSSL_NO_VENDOR=1
COPY backend/ ./
COPY --from=web /src/frontend/dist /src/frontend/dist
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/backend/target \
    cargo build --locked --release && cp target/release/zarovicka /zarovicka

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends libssl3 fonts-dejavu-core \
    && rm -rf /var/lib/apt/lists/* && install -d -o 10001 -g 10001 -m 0700 /data
COPY --from=build /zarovicka /usr/local/bin/zarovicka
ENV ZAROVICKA_DATA=/data ZAROVICKA_BIND=0.0.0.0:8080
USER 10001:10001
EXPOSE 8080
HEALTHCHECK --interval=20s --timeout=5s --start-period=3s CMD ["zarovicka","healthcheck"]
ENTRYPOINT ["zarovicka"]
