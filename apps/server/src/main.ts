// `node apps/server/src/main.ts` starts the wiki. `--sign-in` also prints a new address for
// the owner to sign in, which ends the sessions made with the one before.
import { join } from "node:path";
import { serve } from "@hono/node-server";

import { createApp } from "./app.ts";
import { config } from "./config.ts";
import { openDb } from "./db.ts";
import { Principals } from "./principals.ts";
import { Stories } from "./stories.ts";
import { Wiki } from "./wiki.ts";

const db = await openDb({ url: config.databaseUrl, folder: join(config.data, "db") });
const principals = new Principals(db);
const stories = new Stories({ command: config.lonelyChart, cache: join(config.data, "stories") });
const app = createApp({ wiki: new Wiki(db, stories), principals, web: config.web, drawio: config.drawio });
const token = await principals.ownerToken(process.argv.includes("--sign-in"));

const server = serve({ fetch: app.fetch, port: config.port, hostname: config.host }, () => {
  const address = `http://${config.host}:${config.port}`;
  console.log(`lonely-wiki is at ${address}`);
  if (token) console.log(`Sign in as the owner: ${address}/sign-in#${token}`);
  if (!stories.available) console.log("The command line of lonely-chart was not found: stories are saved but not checked or played. Set LONELY_CHART_BIN.");
  if (!config.drawio) console.log("DRAWIO_URL is not set: draw.io diagrams show their words only.");
});

for (const signal of ["SIGINT", "SIGTERM"] as const) {
  process.on(signal, () => {
    server.close(() => void db.close().then(() => process.exit(0)));
    // An open connection would hold the close for ever.
    setTimeout(() => void db.close().finally(() => process.exit(0)), 2000).unref();
  });
}
