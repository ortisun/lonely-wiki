// Search by meaning, beside the search by words. A model turns each passage of a document into
// a vector, and a question finds the passages whose vectors point the same way. The model is
// one that the installation chooses, through the address that Ollama, LM Studio, vLLM, OpenAI
// and others answer. Without it this is off, and no text leaves the wiki.
import { extract, isBytes } from "@lonely-wiki/core";

import type { Db } from "./db.ts";
import { WikiError } from "./errors.ts";

export interface MeaningOptions {
  /** The address before `/embeddings`, such as `http://localhost:11434/v1`. */
  url: string;
  model: string;
  key?: string | undefined;
}

export interface Close {
  path: string;
  title: string;
  kind: string;
  tags: string[];
  revision: number;
  snippet: string;
}

interface Passage {
  document: number;
  text: string;
  vector: Float32Array;
}

/** Characters of a passage: some paragraphs, under what the smaller models read. */
const PASSAGE = 1200;
const MOST_PASSAGES = 200;
const BATCH = 32;

/** Models that were trained with a word before each text, and answer worse without it. */
const PREFIXES: readonly [RegExp, { passage: string; question: string }][] = [
  [/nomic-embed/i, { passage: "search_document: ", question: "search_query: " }],
  [/(^|[-/])e5-/i, { passage: "passage: ", question: "query: " }],
];

export class Meaning {
  /** Why the last reading failed, or an empty text. */
  problem = "";
  private readonly db: Db;
  private readonly options: MeaningOptions;
  private readonly prefix: { passage: string; question: string };
  private work: Promise<void> = Promise.resolve();
  private passages: Passage[] | null = null;

  constructor(db: Db, options: MeaningOptions) {
    this.db = db;
    this.options = options;
    this.prefix = PREFIXES.find(([name]) => name.test(options.model))?.[1] ?? { passage: "", question: "" };
  }

  /** Read what was published and has no vectors of this model yet. Calls wait for each other. */
  sync(): Promise<void> {
    this.work = this.work.then(async () => {
      try {
        await this.readAll();
        this.problem = "";
      } catch (error) {
        this.problem = error instanceof Error ? error.message : String(error);
        console.error(`The search by meaning is behind, and is tried again after the next change. ${this.problem}`);
      }
    });
    return this.work;
  }

  /** The documents closest to a question, each with its closest passage. */
  async search(question: string, limit: number, hidden: readonly string[] = []): Promise<Close[]> {
    const asked = question.replace(/(?:^|\s)tag:\S+/g, " ").trim();
    if (!asked) return [];
    const [vector] = await this.embed([this.prefix.question + asked], 10_000);
    if (!vector) return [];
    const best = new Map<number, { score: number; text: string }>();
    for (const passage of await this.load()) {
      const score = dot(vector, passage.vector);
      if (score > (best.get(passage.document)?.score ?? -1)) best.set(passage.document, { score, text: passage.text });
    }
    const rows = await this.db.query(
      `select id, path, title, kind, tags, current_revision_id as revision from documents
       where not deleted and id = any($1) and not exists (select 1 from unnest($2::text[]) h where starts_with(path_key, h))`,
      [[...best.keys()], hidden],
    );
    return rows.sort((a, b) => (best.get(b.id)?.score ?? 0) - (best.get(a.id)?.score ?? 0)).slice(0, limit)
      .map(({ id, ...found }) => ({ ...found, snippet: shortened(best.get(id)?.text ?? "") }) as Close);
  }

  private async readAll(): Promise<void> {
    const gone = await this.db.query(
      `delete from passages p using documents d where d.id = p.document_id and (d.deleted or p.model <> $1) returning p.id`, [this.options.model],
    );
    if (gone.length) this.passages = null;
    const waiting = await this.db.query<{ id: number }>(
      `select d.id from documents d where not d.deleted and d.kind <> 'image'
       and not exists (select 1 from passages p where p.document_id = d.id and p.revision_id = d.current_revision_id) order by d.id`,
    );
    // One document that the model refuses does not hold the others; a model that is off does.
    let failed = 0;
    let first: unknown;
    for (const { id } of waiting) {
      try {
        await this.read(id);
        failed = 0;
      } catch (error) {
        first ??= error;
        if (++failed === 3) break;
      }
    }
    if (first) throw first;
  }

  private async read(id: number): Promise<void> {
    const [document] = await this.db.query(
      `select d.path, d.kind, d.title, r.id as revision, r.content from documents d join revisions r on r.id = d.current_revision_id where d.id = $1`, [id],
    );
    if (!document) return;
    // An image or a file has no passages, and its bytes may be in a storage outside.
    const { text } = isBytes(document.kind) ? { text: "" } : extract(document.kind, document.path, document.content);
    // The title goes with every passage, since a passage alone may not say what it is about.
    const texts = split(text).slice(0, MOST_PASSAGES);
    if (!texts.length) texts.push("");
    const vectors: Float32Array[] = [];
    for (let at = 0; at < texts.length; at += BATCH) {
      vectors.push(...await this.embed(texts.slice(at, at + BATCH).map((one) => `${this.prefix.passage}${document.title}\n\n${one}`), 120_000));
    }
    await this.db.transaction(async (tx) => {
      await tx.query("delete from passages where document_id = $1", [id]);
      for (const [index, vector] of vectors.entries()) {
        await tx.query("insert into passages (document_id, revision_id, model, text, vector) values ($1, $2, $3, $4, $5)", [
          id, document.revision, this.options.model, texts[index] || document.title, Buffer.from(vector.buffer, vector.byteOffset, vector.byteLength),
        ]);
      }
    });
    this.passages = null;
  }

  private async load(): Promise<Passage[]> {
    if (this.passages) return this.passages;
    const rows = await this.db.query<{ document_id: number; text: string; vector: Uint8Array }>(
      "select document_id, text, vector from passages where model = $1 order by id", [this.options.model],
    );
    // A copy, because the bytes that the database gives may not start where four-byte numbers can.
    this.passages = rows.map(({ document_id, text, vector }) => ({ document: document_id, text, vector: new Float32Array(Uint8Array.from(vector).buffer) }));
    return this.passages;
  }

  private async embed(texts: readonly string[], patience: number): Promise<Float32Array[]> {
    const { url, model, key } = this.options;
    let answer: { data?: { index: number; embedding: number[] }[] };
    try {
      const response = await fetch(`${url.replace(/\/+$/, "")}/embeddings`, {
        method: "POST", signal: AbortSignal.timeout(patience), redirect: "error",
        headers: { "content-type": "application/json", ...(key ? { authorization: `Bearer ${key}` } : {}) },
        body: JSON.stringify({ model, input: texts }),
      });
      if (!response.ok) throw new Error(`it answered ${response.status}: ${(await response.text()).slice(0, 300)}`);
      answer = await response.json() as typeof answer;
    } catch (error) {
      const cause = error instanceof Error ? ((error.cause as Error | undefined)?.message ?? error.message) : String(error);
      throw new WikiError(502, `The model for the search by meaning, ${model}, does not work: ${cause}`);
    }
    const vectors = [...(answer.data ?? [])].sort((a, b) => a.index - b.index).map(({ embedding }) => unit(Float32Array.from(embedding)));
    if (vectors.length !== texts.length) throw new WikiError(502, `The model ${model} gave ${vectors.length} vectors for ${texts.length} texts.`);
    return vectors;
  }
}

/** Passages at the limits of paragraphs, then of lines, then of words. */
export function split(text: string): string[] {
  const pieces: string[] = [];
  let current = "";
  for (const paragraph of text.split(/\n\s*\n/).flatMap((one) => (one.length > PASSAGE ? one.split("\n") : [one])).flatMap(wrapped)) {
    if (!paragraph.trim()) continue;
    if (current && current.length + paragraph.length > PASSAGE) { pieces.push(current); current = ""; }
    current += `${current ? "\n\n" : ""}${paragraph.trim()}`;
  }
  if (current) pieces.push(current);
  return pieces;
}

function wrapped(text: string): string[] {
  if (text.length <= PASSAGE) return [text];
  const cut = text.lastIndexOf(" ", PASSAGE);
  const at = cut > PASSAGE / 2 ? cut : PASSAGE;
  return [text.slice(0, at), ...wrapped(text.slice(at))];
}

function shortened(text: string): string {
  const line = text.replace(/\s+/g, " ").trim();
  return line.length > 220 ? `${line.slice(0, line.lastIndexOf(" ", 220))} …` : line;
}

function unit(vector: Float32Array): Float32Array {
  const length = Math.sqrt(dot(vector, vector)) || 1;
  return vector.map((one) => one / length);
}

function dot(a: Float32Array, b: Float32Array): number {
  if (a.length !== b.length) return -1;
  let sum = 0;
  for (let index = 0; index < a.length; index++) sum += (a[index] as number) * (b[index] as number);
  return sum;
}
