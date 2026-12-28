# syntax=docker/dockerfile:1
# The wiki for a server: one program, the built screens, git for the mirror, and the command
# line of lonely-chart, which comes from the build context named `lonely-chart`
# (deploy/compose.yml). No Node is in the image: Node only builds the screens and the scripts
# of the interpreter. docs/server-in-rust.md, "The image", says what was measured.
#
#   docker build --build-context lonely-chart=../lonely-chart -t lonely-wiki .
#
# The files that the build may read are listed in .dockerignore.

# The same Debian as the last stage, since the command uses its C library.
FROM rust:1.98.0-slim-trixie AS stories
WORKDIR /src
COPY --from=lonely-chart . .
RUN cargo build --release --locked --bin lonely-chart --target-dir /out && strip /out/release/lonely-chart

# What Node builds is the same for every processor, so this stage runs on the processor of the
# machine that builds, also when the image is for another one.
FROM --platform=$BUILDPLATFORM node:24-trixie-slim AS screens
RUN corepack enable
WORKDIR /app
# deny.toml names the licenses that a package inside a script of the interpreter may have.
COPY package.json pnpm-lock.yaml pnpm-workspace.yaml tsconfig.json deny.toml ./
COPY packages packages
COPY apps/web apps/web
RUN pnpm install --frozen-lockfile --filter "@lonely-wiki/web..." --filter "@lonely-wiki/engine..." \
    && pnpm build && pnpm bundles

# The compiler of rust-toolchain.toml. The image has the C compiler that the cryptography
# (aws-lc-sys) and the interpreter (QuickJS-NG) are built with.
FROM rust:1.100.0-slim-trixie AS program
WORKDIR /src
# rust-toolchain.toml is not copied to the folder of the build: rustup would then fetch rustfmt
# and clippy, which a build does not use. The build stops when the two versions come apart.
COPY rust-toolchain.toml /tmp/rust-toolchain.toml
RUN wanted="$(sed -n 's/^channel = "\(.*\)"/\1/p' /tmp/rust-toolchain.toml)" && have="$(rustc --version | cut -d' ' -f2)" \
    && if [ "$wanted" != "$have" ]; then echo "rust-toolchain.toml names Rust $wanted and this stage has $have: change the FROM line of the stage `program` in Dockerfile." >&2; exit 1; fi
COPY Cargo.toml Cargo.lock ./
COPY crates crates
# The example is part of the program (crates/server/src/example.rs).
COPY examples/payments examples/payments
COPY --from=screens /app/packages/engine/dist packages/engine/dist
ARG TARGETARCH
RUN --mount=type=cache,id=lonely-wiki-cargo-$TARGETARCH,target=/usr/local/cargo/registry \
    --mount=type=cache,id=lonely-wiki-target-$TARGETARCH,target=/src/target \
    cargo build --release --locked -p lonely-wiki-server --bin lonely-wiki \
    && cp target/release/lonely-wiki /lonely-wiki

FROM debian:trixie-slim
# git writes the mirror, when the installation asks for one. It pushes over SSH with
# openssh-client and over HTTPS with ca-certificates. The OTLP client also uses the system
# trust store. The application HTTP client has its own compiled roots.
RUN apt-get update && apt-get install -y --no-install-recommends git ca-certificates openssh-client && rm -rf /var/lib/apt/lists/* \
    && groupadd --gid 1000 wiki && useradd --uid 1000 --gid wiki --home-dir /data --no-create-home --shell /usr/sbin/nologin wiki \
    && mkdir /data && chown wiki:wiki /data
WORKDIR /app
COPY --from=program /lonely-wiki /usr/local/bin/lonely-wiki
COPY --from=screens /app/apps/web/dist apps/web/dist
# The notices of the licenses of the 41 packages inside the scripts of the interpreter.
COPY --from=screens /app/packages/engine/dist/NOTICES.txt /usr/share/doc/lonely-wiki/NOTICES.txt
COPY LICENSE /usr/share/doc/lonely-wiki/LICENSE
COPY --from=stories /out/release/lonely-chart /usr/local/bin/lonely-chart
ENV HOST=0.0.0.0 PORT=4780 WIKI_DATA=/data WIKI_WEB=/app/apps/web/dist LONELY_CHART_BIN=/usr/local/bin/lonely-chart
# The number 1000 is the one of the user `node` of the image that the wiki had while its
# server ran in Node, so a volume that an installation of that time wrote is read by this one.
USER wiki
VOLUME /data
EXPOSE 4780
# The program asks its own /health, so the image needs no other program for it. While the wiki
# starts it is asked every 2 seconds, so what waits for it, such as the proxy, waits little.
HEALTHCHECK --interval=15s --timeout=5s --start-period=30s --start-interval=2s CMD ["lonely-wiki", "--health"]
CMD ["lonely-wiki"]
