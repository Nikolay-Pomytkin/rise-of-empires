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

FROM debian:bookworm-slim@sha256:e67eeead736ff7bbe258ef088bff683635c561b1fcfefad0806c1df4ab49ce0e
RUN useradd --system --no-create-home rise
COPY --from=build /app/target/server-release/rise-server /usr/local/bin/rise-server
COPY LICENSE LICENSING.md /usr/share/doc/rise-server/
USER rise
ENV PORT=8080
EXPOSE 8080
CMD ["rise-server"]
