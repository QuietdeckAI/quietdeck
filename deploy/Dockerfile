# The deck's image: one static-ish binary (glibc, SQLite compiled in) on distroless, running as uid 65532.
# Build from the repository root: docker build -f deploy/Dockerfile -t quietdeck .
# The web app is built first, then embedded in the binary (crates/quietdeck-server/src/web.rs).

# Base images are pinned by digest as well as tag, so a re-pushed tag can't change what we build on; Dependabot moves
# the digests (.github/dependabot.yml). Rust and Node versions move with rust-toolchain.toml and web/.node-version.
FROM node:26.13.1-bookworm-slim@sha256:0042e17d232a87a2cd485be1da7900fca4d10a4ad11b29e9285da1d2e54798c9 AS web
WORKDIR /web
COPY web/package.json web/pnpm-lock.yaml ./
# pnpm at the version package.json's packageManager names (its one source). Not corepack: Node 25 and later images
# don't ship it, and `corepack enable` exits 127 there. DL3016 can't see the version inside $(…): it's pinned there.
# hadolint ignore=DL3016
RUN npm install -g --no-fund --no-audit "$(node -p 'require("./package.json").packageManager')"
RUN --mount=type=cache,target=/root/.local/share/pnpm/store pnpm install --frozen-lockfile
COPY web/ ./
RUN pnpm build

FROM rust:1.100.1-bookworm@sha256:e8e9a26557403bec5a37ba8b0c3f57ec0992f984ade7dee820071ab418a86b85 AS build
# The release's commit and build time (Unix seconds), for Settings: scripts/build-images passes both.
ARG QUIETDECK_COMMIT=
ARG QUIETDECK_BUILT_AT=
ENV QUIETDECK_COMMIT=$QUIETDECK_COMMIT QUIETDECK_BUILT_AT=$QUIETDECK_BUILT_AT
WORKDIR /src
COPY . .
COPY --from=web /web/dist web/dist
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,id=quietdeck-deck-target,target=/src/target \
    cargo build --release --locked -p quietdeck-server \
    && cp target/release/quietdeck-server /quietdeck-server

FROM gcr.io/distroless/cc-debian12:nonroot@sha256:9dac0a79194e45a7da0158a9c6da57b217585af0786db3845d1f0ec1a0dd182f
COPY --from=build /quietdeck-server /usr/local/bin/quietdeck-server
USER 65532:65532
ENV QUIETDECK_DATA_DIR=/data
VOLUME /data
# The app, behind a private HTTPS ingress.
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/quietdeck-server"]
CMD ["serve"]
