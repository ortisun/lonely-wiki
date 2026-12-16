// The stories of lonely-chart. Its command line checks a story and writes it as one page that
// plays with no network; the wiki shows that page in an isolated frame. The pages are a cache,
// named by their content, so the folder can be deleted at any time.
import { execFile } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, statSync } from "node:fs";
import { mkdir, mkdtemp, readFile, rename, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";

export type StoryResult =
  | { state: "ready"; hash: string; diagnostics: string }
  | { state: "refused"; diagnostics: string }
  /** There is no compiler, so nothing is known of the story. */
  | { state: "unchecked"; diagnostics: string };

const TIMEOUT = 15_000;
const MOST_AT_ONCE = 4;

export class Stories {
  private readonly command: string | undefined;
  private readonly cache: string;
  private running = 0;
  private readonly waiting: (() => void)[] = [];

  constructor(options: { command?: string | undefined; cache: string }) {
    this.command = options.command;
    this.cache = options.cache;
    mkdirSync(this.cache, { recursive: true });
  }

  get available(): boolean {
    return this.command !== undefined && existsSync(this.command);
  }

  /** Build a story with the files it names, by the path it gives each one. */
  async build(content: string, files: ReadonlyMap<string, Buffer> = new Map()): Promise<StoryResult> {
    if (!this.command || !this.available) {
      return { state: "unchecked", diagnostics: "The command line of lonely-chart was not found. Set LONELY_CHART_BIN to its path." };
    }
    // Another build of lonely-chart writes another page for the same story.
    const { mtimeMs, size } = statSync(this.command);
    const digest = createHash("sha256").update(`${mtimeMs}:${size}\n${content.length}\n${content}`);
    for (const [path, bytes] of [...files].sort(([a], [b]) => (a < b ? -1 : 1))) digest.update(`\n${path}\n${bytes.length}\n`).update(bytes);
    const hash = digest.digest("hex");
    if (existsSync(this.file(hash))) return { state: "ready", hash, diagnostics: "" };
    if (this.running >= MOST_AT_ONCE) await new Promise<void>((resume) => this.waiting.push(resume));
    this.running++;
    const folder = await mkdtemp(join(tmpdir(), "lonely-wiki-"));
    try {
      // XML is the other spelling of LCL, and its extension says so.
      const name = /^\uFEFF?\s*</.test(content) ? "story.lcl.xml" : "story.lcl";
      const source = join(folder, name);
      await writeFile(source, content);
      for (const [path, bytes] of files) {
        await mkdir(dirname(join(folder, path)), { recursive: true });
        await writeFile(join(folder, path), bytes);
      }
      const { ok, output } = await run(this.command, ["build", "--html", "--play-only", source]);
      const diagnostics = output.replaceAll(source, name).replace(/^(Wrote|Checked) .*$/gm, "").trim();
      const page = join(folder, "story.html");
      if (!ok || !existsSync(page)) return { state: "refused", diagnostics: diagnostics || "The story was not built." };
      const partial = `${this.file(hash)}.${process.pid}.${Math.random().toString(36).slice(2)}`;
      await writeFile(partial, await readFile(page));
      await rename(partial, this.file(hash));
      return { state: "ready", hash, diagnostics };
    } finally {
      await rm(folder, { recursive: true, force: true });
      this.running--;
      this.waiting.shift()?.();
    }
  }

  async page(hash: string): Promise<string | null> {
    if (!/^[0-9a-f]{64}$/.test(hash)) return null;
    return readFile(this.file(hash), "utf8").catch(() => null);
  }

  private file(hash: string): string {
    return join(this.cache, `${hash}.html`);
  }
}

function run(command: string, args: string[]): Promise<{ ok: boolean; output: string }> {
  return new Promise((resolve) => {
    execFile(command, args, { timeout: TIMEOUT, maxBuffer: 4 * 1024 * 1024, env: {} }, (error, stdout, stderr) => {
      const late = error?.killed ? "\nThe story took longer than 15 seconds to build." : "";
      resolve({ ok: !error, output: `${stdout}\n${stderr}${late}` });
    });
  });
}
