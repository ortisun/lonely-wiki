import { existsSync } from "node:fs";
import { join } from "node:path";

const root = join(import.meta.dirname, "../../..");
const data = process.env.WIKI_DATA ?? join(root, "data");
// A command line of lonely-chart put beside the data, or the one built in a sibling checkout.
const lonelyChart = [join(data, "bin/lonely-chart"), join(root, "../lonely-chart/target/release/lonely-chart")].find((file) => existsSync(file));

const port = Number(process.env.PORT ?? 4780);
const host = process.env.HOST ?? "127.0.0.1";
const { OIDC_ISSUER: issuer, OIDC_CLIENT_ID: clientId } = process.env;
/** The address of the wiki as a browser opens it. */
const address = (process.env.WIKI_URL || `http://${host}:${port}`).replace(/\/+$/, "");
const roles = ["reader", "proposer", "editor"] as const;

export const config = {
  port,
  /** Only this machine, unless the installation says otherwise. */
  host,
  address,
  /** An identity provider for people to sign in with. Both, or people sign in with a token. */
  oidc: issuer && clientId ? {
    issuer, clientId, clientSecret: process.env.OIDC_CLIENT_SECRET, role: roles.find((one) => one === process.env.OIDC_ROLE),
    trustEmail: process.env.OIDC_TRUST_EMAIL === "1", wiki: address,
  } : undefined,
  databaseUrl: process.env.DATABASE_URL,
  data,
  lonelyChart: process.env.LONELY_CHART_BIN ?? lonelyChart,
  /** Whether a person who writes may ask Crossref for papers to cite. The words of the question leave the wiki. */
  sources: process.env.SOURCES === "crossref",
  /** A folder of its own, where each change becomes a commit of git. */
  mirror: process.env.WIKI_MIRROR,
  /** Whether each commit also goes to the remote `origin` of that folder. */
  mirrorPush: process.env.WIKI_MIRROR_PUSH === "1",
  /** The model for the search by meaning. Both, or the search is by words only. */
  embeddings: process.env.EMBEDDINGS_URL && process.env.EMBEDDINGS_MODEL
    ? { url: process.env.EMBEDDINGS_URL, model: process.env.EMBEDDINGS_MODEL, key: process.env.EMBEDDINGS_KEY } : undefined,
  drawio: process.env.DRAWIO_URL,
  /**
   * The server that sends the email of the wiki, such as `smtps://user:password@mail.example.com`,
   * and who the messages come from. Both, or the wiki sends no email.
   */
  mail: process.env.SMTP_URL && process.env.MAIL_FROM
    // A notice waits some minutes for others, so that ten saves are one message.
    ? { url: process.env.SMTP_URL, from: process.env.MAIL_FROM, wait: Math.max(0, Number(process.env.MAIL_WAIT_MINUTES ?? 5) || 0) * 60_000 } : undefined,
  /**
   * A bucket for the bytes of images and files, of S3 or of a service that speaks its language:
   * the address that reaches the bucket, the region (`auto` for R2) and a key that reads and
   * writes it. All three of address, key and secret, or the bytes stay in the database.
   */
  files: process.env.FILES_URL && process.env.FILES_KEY_ID && process.env.FILES_SECRET
    ? { url: process.env.FILES_URL, region: process.env.FILES_REGION || "auto", keyId: process.env.FILES_KEY_ID, secret: process.env.FILES_SECRET } : undefined,
  /** How many people make a passage one that everyone sees underlined. Never fewer than two. */
  popular: Math.max(2, Math.floor(Number(process.env.POPULAR_HIGHLIGHTS)) || 3),
  web: join(root, "apps/web/dist"),
};
