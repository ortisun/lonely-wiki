// A copy of the wiki as a folder of files under git: one commit for each published change, by
// its author, on its day. The wiki stays the source. The folder is for reading, for tools that
// work on files, and for leaving: everything written is in it, with its history.
import { execFile } from "node:child_process";
import { existsSync } from "node:fs";
import { mkdir, rm, rmdir, writeFile } from "node:fs/promises";
import { dirname, join } from "node:path";

import type { Row } from "./db.ts";
import { contentOf } from "./files.ts";
import type { Wiki } from "./wiki.ts";

const TRAILER = "Wiki-Revision";
/** What git does not get of the environment of the server: the secrets of the wiki, and the variables that would send git to another repository. */
const WITHHELD = [
  "DATABASE_URL", "SMTP_URL", "FILES_SECRET", "OIDC_CLIENT_SECRET", "EMBEDDINGS_KEY",
  "GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_OBJECT_DIRECTORY", "GIT_ALTERNATE_OBJECT_DIRECTORIES", "GIT_COMMON_DIR", "GIT_NAMESPACE",
];

/** Whether a path stays in the folder of the mirror and out of its `.git`. */
export const inside = (path: string) => path.split("/").every((part) => part !== ".." && part.toLowerCase() !== ".git");

/** The environment that git gets, from the one of the server. */
export const kept = (all: NodeJS.ProcessEnv) => Object.fromEntries(Object.entries(all).filter(([name]) => !WITHHELD.includes(name)));

export class Mirror {
  /** Why the last copy failed, or an empty text. */
  problem = "";
  private readonly wiki: Wiki;
  private readonly folder: string;
  private readonly push: boolean;
  private work: Promise<void> = Promise.resolve();

  constructor(wiki: Wiki, options: { folder: string; push?: boolean }) {
    this.wiki = wiki;
    this.folder = options.folder;
    this.push = options.push ?? false;
  }

  /** Copy what was published since the last commit. Calls wait for each other. */
  sync(): Promise<void> {
    this.work = this.work.then(async () => {
      try {
        await this.copy();
        this.problem = "";
      } catch (error) {
        this.problem = error instanceof Error ? error.message : String(error);
        console.error(`The mirror in git failed, and is tried again after the next change. ${this.problem}`);
      }
    });
    return this.work;
  }

  private async copy(): Promise<void> {
    await mkdir(this.folder, { recursive: true });
    if (!existsSync(join(this.folder, ".git"))) await this.git(["init", "--quiet", "--initial-branch=main"]);
    const groups = new Map<number, Row[]>();
    for (const revision of await this.wiki.revisionsAfter(await this.last())) {
      groups.set(revision.change, [...(groups.get(revision.change) ?? []), revision]);
    }
    for (const revisions of groups.values()) await this.commit(revisions);
    if (this.push && groups.size) await this.git(["push", "--quiet", "origin", "HEAD"]);
  }

  /** The last revision that has a commit, 0 for a new folder. */
  private async last(): Promise<number> {
    const empty = await this.git(["rev-parse", "--verify", "--quiet", "HEAD"]).then(() => false, () => true);
    if (empty) return 0;
    const found = await this.git(["log", "-1", `--grep=^${TRAILER}: `, `--format=%(trailers:key=${TRAILER},valueonly)`]);
    const last = Number(found.trim());
    if (!Number.isInteger(last) || last < 1) throw new Error(`${this.folder} is a git repository with other commits. Give the mirror a folder of its own.`);
    return last;
  }

  private async commit(revisions: Row[]): Promise<void> {
    const gone = new Set<string>();
    const written = new Set<string>();
    for (const { before, path, action } of revisions) {
      if (before && before !== path) gone.add(before);
      if (action === "delete") gone.add(path);
    }
    // Before anything is written: the wiki refuses such a path, and a row that came another way is not followed.
    for (const { path, before } of revisions) {
      for (const one of [path, before]) {
        if (typeof one === "string" && !inside(one)) throw new Error(`The mirror does not write \`${one}\`: it is outside the folder of the mirror, or inside its .git.`);
      }
    }
    // Remove first: in one change a document can take the path another one had.
    for (const path of gone) {
      await rm(join(this.folder, path), { force: true });
      await this.prune(dirname(path));
    }
    for (const revision of revisions) {
      if (revision.action === "delete") continue;
      const file = join(this.folder, revision.path);
      await mkdir(dirname(file), { recursive: true });
      await writeFile(file, contentOf(revision as never));
      written.add(revision.path);
    }
    const [first] = revisions as [Row];
    // Apart from the files: on a disk that ignores case, `a.md` is there after `A.md` is gone.
    await this.stage(["rm", "--cached", "--quiet", "--ignore-unmatch"], gone);
    await this.stage(["add", "--force"], written);
    const name = first.author;
    const date = new Date(first.created_at).toISOString();
    const approved = first.approved_by ? `Approved-By: ${first.approved_by}\n` : "";
    const last = Math.max(...revisions.map(({ id }) => id as number));
    await this.git(["commit", "--quiet", "--allow-empty", "--no-verify", "--cleanup=verbatim", "--file=-"], {
      input: `${first.message}\n\n${approved}${TRAILER}: ${last}\n`,
      env: {
        GIT_AUTHOR_NAME: name, GIT_AUTHOR_EMAIL: "wiki@localhost", GIT_AUTHOR_DATE: date,
        GIT_COMMITTER_NAME: "lonely-wiki", GIT_COMMITTER_EMAIL: "wiki@localhost", GIT_COMMITTER_DATE: date,
      },
    });
  }

  private async stage(command: string[], paths: ReadonlySet<string>): Promise<void> {
    if (!paths.size) return;
    await this.git([...command, "--pathspec-from-file=-", "--pathspec-file-nul"], { input: [...paths].map((path) => `:(literal)${path}`).join("\0") });
  }

  /** Remove the folders that a move or a deletion left empty. */
  private async prune(folder: string): Promise<void> {
    for (let at = folder; at !== "." && at !== ""; at = dirname(at)) {
      if (!(await rmdir(join(this.folder, at)).then(() => true, () => false))) return;
    }
  }

  private git(args: string[], options: { input?: string; env?: Record<string, string> } = {}): Promise<string> {
    return new Promise((resolve, reject) => {
      const child = execFile("git", ["-c", "core.quotePath=false", "-c", "commit.gpgSign=false", "-c", "core.autocrlf=false", "-c", "core.ignoreCase=false", ...args], {
        cwd: this.folder, timeout: 60_000, maxBuffer: 64 * 1024 * 1024,
        env: { ...kept(process.env), GIT_TERMINAL_PROMPT: "0", ...options.env },
      }, (error, stdout, stderr) => (error ? reject(new Error(`git ${args[0]}: ${stderr.trim() || error.message}`)) : resolve(stdout)));
      child.stdin?.on("error", () => undefined);
      child.stdin?.end(options.input ?? "");
    });
  }
}
