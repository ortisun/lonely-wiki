import { existsSync } from "node:fs";
import { join } from "node:path";

const root = join(import.meta.dirname, "../../..");
const data = process.env.WIKI_DATA ?? join(root, "data");
// A command line of lonely-chart put beside the data, or the one built in a sibling checkout.
const lonelyChart = [join(data, "bin/lonely-chart"), join(root, "../lonely-chart/target/release/lonely-chart")].find((file) => existsSync(file));

export const config = {
  port: Number(process.env.PORT ?? 4780),
  /** Only this machine, unless the installation says otherwise. */
  host: process.env.HOST ?? "127.0.0.1",
  databaseUrl: process.env.DATABASE_URL,
  data,
  lonelyChart: process.env.LONELY_CHART_BIN ?? lonelyChart,
  /** A folder of its own, where each change becomes a commit of git. */
  mirror: process.env.WIKI_MIRROR,
  /** Whether each commit also goes to the remote `origin` of that folder. */
  mirrorPush: process.env.WIKI_MIRROR_PUSH === "1",
  /** The model for the search by meaning. Both, or the search is by words only. */
  embeddings: process.env.EMBEDDINGS_URL && process.env.EMBEDDINGS_MODEL
    ? { url: process.env.EMBEDDINGS_URL, model: process.env.EMBEDDINGS_MODEL, key: process.env.EMBEDDINGS_KEY } : undefined,
  drawio: process.env.DRAWIO_URL,
  web: join(root, "apps/web/dist"),
};
