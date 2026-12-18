# Build from the workspace root with docker build -f server/Dockerfile .
FROM rust:1-bookworm@sha256:e8e9a26557403bec5a37ba8b0c3f57ec0992f984ade7dee820071ab418a86b85 AS build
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

FROM oven/bun:1-slim@sha256:b780593f3e10918cbdaec3d5a08d52224b9198069a65eb47812085c2ec007643 AS admin-build
WORKDIR /admin
COPY server/admin/package.json server/admin/bun.lock ./
RUN bun install --frozen-lockfile
COPY server/admin/index.html server/admin/tsconfig.json server/admin/vite.config.ts ./
COPY server/admin/src/ ./src/
RUN bun run build

FROM debian:bookworm-slim@sha256:e67eeead736ff7bbe258ef088bff683635c561b1fcfefad0806c1df4ab49ce0e
RUN useradd --system --no-create-home rise
COPY --from=build /app/target/server-release/rise-server /usr/local/bin/rise-server
COPY --from=admin-build /admin/dist /usr/share/rise-server/admin
COPY LICENSE LICENSING.md /usr/share/doc/rise-server/
USER rise
ENV PORT=8080
ENV STATS_ADMIN_DIR=/usr/share/rise-server/admin
EXPOSE 8080
CMD ["rise-server"]
