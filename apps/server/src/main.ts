// `node apps/server/src/main.ts` starts the wiki. `--sign-in` also prints a new address for
// the owner to sign in, and forgets the password, the second factor and the sessions of before.
// `--new-owner-address` does only that and ends, beside a wiki that runs on PostgreSQL.
// `--example` runs a wiki apart, in `data/example`, filled with the documents of `examples/`.
import type { Server } from "node:http";
import { join } from "node:path";
import { serve } from "@hono/node-server";

import { createApp } from "./app.ts";
import { config } from "./config.ts";
import { openDb } from "./db.ts";
import { fill } from "./example.ts";
import { Mail, smtp } from "./mail.ts";
import { Meaning } from "./meaning.ts";
import { Mirror } from "./mirror.ts";
import { Oidc } from "./oidc.ts";
import { Principals } from "./principals.ts";
import { Sources } from "./sources.ts";
import { Stories } from "./stories.ts";
import { Files, s3 } from "./store.ts";
import { Together } from "./together.ts";
import { Wiki } from "./wiki.ts";

const example = process.argv.includes("--example");
const data = example ? join(config.data, "example") : config.data;
const db = await openDb({ url: example ? undefined : config.databaseUrl, folder: join(data, "db") });
const principals = new Principals(db);
if (process.argv.includes("--new-owner-address")) {
  console.log(`Sign in as the owner: ${config.address}/sign-in#${await principals.ownerToken(true)}`);
  await db.close();
  process.exit(0);
}
const stories = new Stories({ command: config.lonelyChart, cache: join(data, "stories") });
const files = new Files(config.files && s3(config.files));
const wiki = new Wiki(db, stories, files);
if (process.argv.includes("--files-to-storage")) {
  console.log(`Moved ${await wiki.moveToStorage()} versions of images and files to ${files.store?.name}.`);
  await db.close();
  process.exit(0);
}
const mirror = config.mirror && !example ? new Mirror(wiki, { folder: config.mirror, push: config.mirrorPush }) : undefined;
const meaning = config.embeddings ? new Meaning(db, config.embeddings) : undefined;
const mail = config.mail ? new Mail(db, principals, { send: smtp(config.mail.url, config.mail.from), address: config.address, wait: config.mail.wait }) : undefined;
const follow = () => { void mirror?.sync(); void meaning?.sync(); };
wiki.onPublished = follow;
// Several people write one text at once, over connections that the server keeps open.
const together = new Together(wiki, principals);
const app = createApp({ wiki, principals, together, sources: config.sources ? new Sources() : undefined, web: config.web, drawio: config.drawio, mirror, meaning, mail, address: config.address, popular: config.popular, oidc: config.oidc && new Oidc(principals, config.oidc) });
// A notice waits some minutes for others, so the email is looked at every minute.
if (mail) setInterval(() => void mail.sync(), 60_000).unref();
const token = await principals.ownerToken(process.argv.includes("--sign-in"));
if (example) await fill(wiki, principals);

const server = serve({ fetch: app.fetch, port: config.port, hostname: config.host }, () => {
  const { address } = config;
  console.log(`lonely-wiki is at ${address}`);
  follow();
  if (token) console.log(`Sign in as the owner: ${address}/sign-in#${token}`);
  if (!stories.available) console.log("The command line of lonely-chart was not found: stories are saved but not checked or played. Set LONELY_CHART_BIN.");
  if (!config.drawio) console.log("DRAWIO_URL is not set: draw.io diagrams show their words only.");
  if (!mail) console.log("SMTP_URL and MAIL_FROM are not set: the wiki sends no email.");
  if (files.store) console.log(`Images and files are kept at ${files.store.name}.`);
});

together.attach(server as Server);

server.on("error", (error: NodeJS.ErrnoException) => {
  if (error.code !== "EADDRINUSE") throw error;
  console.error(`Another program uses the port ${config.port}. Choose one with PORT, such as PORT=4790.`);
  process.exit(1);
});

for (const signal of ["SIGINT", "SIGTERM"] as const) {
  process.on(signal, () => {
    together.close();
    server.close(() => void db.close().then(() => process.exit(0)));
    // An open connection would hold the close for ever.
    setTimeout(() => void db.close().finally(() => process.exit(0)), 2000).unref();
  });
}
