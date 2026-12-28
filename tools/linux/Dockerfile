# syntax=docker/dockerfile:1
# The machine of tools/linux/check.sh: what `pnpm check` needs on Linux, and nothing of the
# wiki. It is what the workflow of .github/workflows/check.yml sets up on its runner: Node 24
# with pnpm, the Rust of rust-toolchain.toml with rustfmt and clippy, a C compiler, cargo-deny,
# and the programs that the tests run: git, unzip and those of a Debian.
FROM node:24-trixie-slim AS node

FROM rust:1.100.0-slim-trixie
# The image of Rust has the C compiler. git is for the tests of the mirror, unzip for one test
# of the export.
RUN apt-get update && apt-get install -y --no-install-recommends git unzip && rm -rf /var/lib/apt/lists/* \
    && rustup component add rustfmt clippy
COPY --from=node /usr/local/bin/node /usr/local/bin/node
COPY --from=node /usr/local/lib/node_modules /usr/local/lib/node_modules
RUN ln -s ../lib/node_modules/corepack/dist/corepack.js /usr/local/bin/corepack && corepack enable
# The version is the one of the workflow. Four crates at a time: the build of an image has no
# limit of memory, and on a processor that Docker imitates each compiler takes more.
RUN cargo install --locked --jobs 4 cargo-deny@0.19.9 && rm -rf /usr/local/cargo/registry
# The tests run as a person without rights, as on the runner: a test of a folder that cannot
# be written would pass as root for the wrong reason.
RUN useradd --uid 1000 --create-home check \
    && mkdir -p /work /cache/target /cache/pnpm /usr/local/cargo/registry /usr/local/cargo/git \
    && chown -R check:check /work /cache /usr/local/cargo/registry /usr/local/cargo/git
USER check
# The test programs are built without the tables of a debugger, which no test reads: with
# them, linking forty programs side by side needs several GiB.
ENV CARGO_TARGET_DIR=/cache/target CARGO_PROFILE_DEV_DEBUG=0 COREPACK_ENABLE_DOWNLOAD_PROMPT=0 CI=true
WORKDIR /work
