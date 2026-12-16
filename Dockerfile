# syntax=docker/dockerfile:1
# The wiki for a server: its screens built, its dependencies and the command line of
# lonely-chart, which comes from the build context named `lonely-chart` (deploy/compose.yml).

# The same Debian as the last stage, since the command uses its C library.
FROM rust:1.98.0-slim-trixie AS stories
WORKDIR /src
COPY --from=lonely-chart . .
RUN cargo build --release --locked --bin lonely-chart --target-dir /out && strip /out/release/lonely-chart

FROM node:24-trixie-slim AS source
RUN corepack enable
WORKDIR /app
COPY package.json pnpm-lock.yaml pnpm-workspace.yaml tsconfig.json ./
COPY packages packages
COPY apps apps

FROM source AS screens
RUN pnpm install --frozen-lockfile && pnpm build

FROM source AS server
RUN pnpm install --frozen-lockfile --prod --filter "@lonely-wiki/server..."

FROM node:24-trixie-slim
# git writes the mirror, when the installation asks for one.
RUN apt-get update && apt-get install -y --no-install-recommends git ca-certificates openssh-client && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=server /app .
COPY --from=screens /app/apps/web/dist apps/web/dist
COPY --from=stories /out/release/lonely-chart /usr/local/bin/lonely-chart
RUN mkdir /data && chown node:node /data
ENV NODE_ENV=production HOST=0.0.0.0 PORT=4780 WIKI_DATA=/data LONELY_CHART_BIN=/usr/local/bin/lonely-chart
USER node
VOLUME /data
EXPOSE 4780
HEALTHCHECK --interval=15s --timeout=5s --start-period=30s CMD ["node", "-e", "fetch('http://127.0.0.1:4780/health').then((r) => process.exit(r.ok ? 0 : 1), () => process.exit(1))"]
CMD ["node", "apps/server/src/main.ts"]
