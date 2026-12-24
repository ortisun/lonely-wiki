// The wiki as one person or agent may see it. The screens and the tools for agents read only
// through a view, so a folder that is closed to someone is closed in every answer: the pages,
// the search, the graph, the history, the changes, the stories and the export. What is hidden
// is answered as what does not exist.
import { type Kind, fold } from "@lonely-wiki/core";

import type { Row } from "./db.ts";
import { WikiError } from "./errors.ts";
import { type Principal, VISITOR, covers } from "./principals.ts";
import { type EditInput, type Wiki, protectedAmong, walk } from "./wiki.ts";

export class View {
  readonly user: Principal;
  /** The closed folders this user does not read, folded, each with its last slash. */
  readonly hidden: readonly string[];
  private readonly wiki: Wiki;

  constructor(wiki: Wiki, user: Principal, hidden: readonly string[]) {
    this.wiki = wiki;
    this.user = user;
    this.hidden = hidden;
  }

  /** A visitor reads what is published now: nothing deleted, and no version before it. */
  private get visitor(): boolean {
    return this.user.id === VISITOR.id;
  }

  readonly sees = (path: string): boolean => {
    const key = fold(path);
    return !this.hidden.some((rule) => covers(rule, key));
  };

  async list() {
    return (await this.wiki.list()).filter(({ path }) => this.sees(path));
  }

  async read(path: string): Promise<Row> {
    const missing = new WikiError(404, `There is no document at \`${path}\`.`);
    if (!this.sees(path.replace(/^\/+/, ""))) throw missing;
    const document = await this.wiki.read(path);
    if (!this.sees(document.path) || (this.visitor && document.deleted)) throw missing;
    return document;
  }

  /** What a document names. A document that is hidden looks like one that nobody wrote. */
  async outgoing(id: number) {
    return (await this.wiki.outgoing(id)).map((link) => (link.path && !this.sees(link.path)
      ? { ...link, path: null, title: null, kind: null, revision: null } : link));
  }

  async backlinks(id: number) {
    return (await this.wiki.backlinks(id)).filter(({ path }) => this.sees(path));
  }

  /** Who wrote a document first and when, and how many versions of it this reader may see. */
  async origin(document: Row) {
    const seen = (await this.wiki.history(document.id)).filter((one) => this.sees(one.path));
    const first = seen.at(-1);
    return {
      created_at: first?.created_at ?? document.updated_at, created_by: first?.author ?? document.author,
      created_by_kind: first?.author_kind ?? "person", revisions: this.visitor ? null : seen.length,
    };
  }

  /** A version written while the document was in a closed folder stays closed after it moves out. */
  async history(path: string) {
    return (await this.wiki.history((await this.read(path)).id)).filter((one) => this.sees(one.path));
  }

  async revision(id: number) {
    const revision = await this.wiki.revision(id);
    if (!this.sees(revision.path) || !this.sees(revision.document_path) || (this.visitor && !revision.current)) throw new WikiError(404, `There is no revision ${id}.`);
    return revision;
  }

  async contents() {
    return (await this.wiki.contents()).filter(({ path }) => this.sees(path));
  }

  search(words: string, limit?: number) {
    return this.wiki.search(words, limit, this.hidden);
  }

  /** The documents close to a text that this reader writes at `path`. */
  related(text: string, path: string, limit?: number) {
    return this.wiki.related(text, path, limit, this.hidden);
  }

  async graph() {
    const { nodes, edges } = await this.wiki.graph();
    const seen = nodes.filter(({ path }) => this.sees(path));
    const ids = new Set(seen.map(({ id }) => id));
    return { nodes: seen, edges: edges.filter(({ from, to }) => ids.has(from) && ids.has(to)) };
  }

  async neighbors(path: string, steps: number) {
    const [center, graph] = await Promise.all([this.read(path), this.graph()]);
    return walk(graph, center.id, steps);
  }

  upkeep() {
    return this.wiki.upkeep(this.hidden);
  }

  async finder(path: string): Promise<(target: string) => { path: string; kind: Kind; title: string; revision: number } | null> {
    const { resolver, byId } = await this.wiki.resolver(undefined, this.sees);
    return (target) => {
      const document = byId.get(resolver.resolve(target, path) ?? 0);
      return document ? { path: document.path, kind: document.kind, title: document.title, revision: document.current_revision_id } : null;
    };
  }

  /** The story as it is published, for whoever may not ask to build another text. */
  async published(path: string) {
    const document = await this.read(path);
    if (document.kind !== "lonely-chart") throw new WikiError(404, `\`${path}\` is not a story.`);
    return this.story(document.path, document.content);
  }

  story(path: string, content: string) {
    return this.wiki.story(path, content, this.sees);
  }

  /** Whether the compiler of lonely-chart is here to check a story. Without it a story is saved as it is written. */
  get storiesChecked(): boolean {
    return this.wiki.stories.available;
  }

  /** The last published changes as this reader may be told them: the feed of a public wiki. */
  news(most?: number) {
    return this.wiki.news(this.sees, most);
  }

  changes(status?: string) {
    return this.wiki.changes(status, this.sees);
  }

  /** A change, with the document of it that only some people change, when the reader is not one of them. */
  async change(id: number) {
    const change = await this.wiki.change(id, this.sees);
    const paths = (change.edits as { path: string; new_path: string | null }[]).flatMap((edit) => [edit.path, edit.new_path ?? edit.path]);
    return Object.assign(change, { protected: protectedAmong(this.user, paths) ?? null });
  }

  check(edits: readonly EditInput[]) {
    this.requireOpen(edits);
    return this.wiki.check(edits, this.sees);
  }

  submit(input: { message: string; edits: readonly EditInput[]; publish: boolean }) {
    this.requireOpen(input.edits);
    return this.wiki.submit(this.user, input, this.sees);
  }

  async approve(id: number, note: string) {
    await this.requireWhole(id);
    return this.wiki.approve(this.user, id, note, this.sees);
  }

  async reject(id: number, note: string) {
    await this.requireWhole(id);
    return this.wiki.reject(this.user, id, note);
  }

  async restore(id: number) {
    await this.revision(id);
    return this.wiki.restore(this.user, id, this.sees);
  }

  /** The name of a closed folder is no secret; what is in it is. */
  private requireOpen(edits: readonly EditInput[]): void {
    for (const path of edits.flatMap((edit) => [edit.path, edit.new_path ?? edit.path])) {
      if (!this.sees(path.trim().replace(/^\/+/, ""))) throw new WikiError(403, `\`${path}\` is in a folder that is closed to ${this.user.name}.`);
    }
  }

  /** Whoever decides a change reads all of it, and is one of those who change each of its documents. */
  private async requireWhole(id: number): Promise<void> {
    const change = await this.change(id);
    if (change.closed) throw new WikiError(403, "This change also touches a folder that is closed to you. Someone who reads all of it decides.");
    if (change.protected) throw new WikiError(403, `Only some people change \`${change.protected}\`. One of them decides.`);
  }
}
