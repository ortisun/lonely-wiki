import { existsSync } from "node:fs";
import { join } from "node:path";

const root = join(import.meta.dirname, "../../..");
// The sibling checkout of lonely-chart, when its command line is built.
const sibling = join(root, "../lonely-chart/target/release/lonely-chart");

export const config = {
  port: Number(process.env.PORT ?? 4780),
  /** Only this machine, unless the installation says otherwise. */
  host: process.env.HOST ?? "127.0.0.1",
  databaseUrl: process.env.DATABASE_URL,
  data: process.env.WIKI_DATA ?? join(root, "data"),
  lonelyChart: process.env.LONELY_CHART_BIN ?? (existsSync(sibling) ? sibling : undefined),
  drawio: process.env.DRAWIO_URL,
  web: join(root, "apps/web/dist"),
};
