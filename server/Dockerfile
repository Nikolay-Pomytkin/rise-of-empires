# Build from the workspace root with docker build -f server/Dockerfile .
FROM rust:1-bookworm@sha256:ee8a3230f0354f37138a93947f3e75893448215e160623e125340aa2da114b1d AS build
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
# Cargo discovers all workspace members even when building only the server.
COPY client/Cargo.toml client/
COPY client/src/main.rs client/src/
COPY tools/Cargo.toml tools/
COPY tools/src/bin/ tools/src/bin/
COPY assets/data/ assets/data/
COPY shared/ shared/
COPY protocol/ protocol/
COPY sim/ sim/
COPY server/Cargo.toml server/
COPY server/src/ server/src/
RUN cargo build --locked --profile server-release -p rise-server --bin rise-server

FROM oven/bun:1-slim@sha256:87bb0c95059d336a4f0eeb75385e4035a6027e7323ac0d91587c2fa83e44123d AS admin-build
WORKDIR /admin
COPY server/admin/package.json server/admin/bun.lock ./
RUN bun install --frozen-lockfile
COPY server/admin/index.html server/admin/tsconfig.json server/admin/vite.config.ts ./
COPY server/admin/src/ ./src/
RUN bun run build

FROM debian:bookworm-slim@sha256:8fc23199a66929a35c183c2592c022cd5a99f07fd512fc0e1b9cee4b7329fe2c
RUN useradd --system --no-create-home rise
COPY --from=build /app/target/server-release/rise-server /usr/local/bin/rise-server
COPY --from=admin-build /admin/dist /usr/share/rise-server/admin
COPY LICENSE LICENSING.md /usr/share/doc/rise-server/
USER rise
ENV PORT=8080
ENV STATS_ADMIN_DIR=/usr/share/rise-server/admin
EXPOSE 8080
CMD ["rise-server"]
