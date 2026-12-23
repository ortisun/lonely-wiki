// Where the bytes of images and files are kept. Without a storage they stay in the database,
// in base64, beside the text of the other documents. With one, each file goes to a bucket of
// S3 or of any service that speaks its language, such as Cloudflare R2, MinIO or Backblaze B2,
// under the fingerprint of its bytes, and the database keeps only that name.
import { createHash } from "node:crypto";
import { isBytes, kindOf } from "@lonely-wiki/core";
import { AwsClient } from "aws4fetch";

import { WikiError } from "./errors.ts";

export interface Store {
  /** What the storage is, for a message: the address of the bucket, without any secret. */
  readonly name: string;
  put(key: string, bytes: Buffer): Promise<void>;
  /** The bytes, or null when the storage has nothing under this key. */
  get(key: string): Promise<Buffer | null>;
}

/**
 * A bucket, by the address that reaches it: `https://<account>.r2.cloudflarestorage.com/wiki`
 * for R2, `https://wiki.s3.eu-west-1.amazonaws.com` for S3. A path after the bucket is a
 * folder inside it.
 */
export function s3(options: { url: string; region: string; keyId: string; secret: string }): Store {
  const base = options.url.replace(/\/+$/, "");
  const client = new AwsClient({ accessKeyId: options.keyId, secretAccessKey: options.secret, service: "s3", region: options.region });
  const refused = async (answer: Response, doing: string): Promise<Error> =>
    new Error(`The storage of files answered ${answer.status} to ${doing}. ${(await answer.text()).replace(/\s+/g, " ").slice(0, 200)}`.trim());
  return {
    name: new URL(base).host + new URL(base).pathname,
    async put(key, bytes) {
      const answer = await client.fetch(`${base}/${key}`, { method: "PUT", body: new Uint8Array(bytes), headers: { "content-type": "application/octet-stream" } });
      if (!answer.ok) throw await refused(answer, "a write");
    },
    async get(key) {
      const answer = await client.fetch(`${base}/${key}`);
      if (answer.status === 404) return null;
      if (!answer.ok) throw await refused(answer, "a reading");
      return Buffer.from(await answer.arrayBuffer());
    },
  };
}

const REFERENCE = /^blob:sha256:[0-9a-f]{64}$/;
/** The bytes read from the storage that the wiki keeps in memory, so a page read twice asks once. */
const MOST_KEPT = 64 * 1024 * 1024;

/**
 * The content of an image or a file, in the database or in the storage. Everything else in the
 * wiki sees base64, as before: `keep` gives what to write in the database, and `whole` gives
 * the base64 back from what was read.
 */
export class Files {
  readonly store: Store | undefined;
  private readonly kept = new Map<string, string>();
  private size = 0;

  constructor(store?: Store) {
    this.store = store;
  }

  /** What the database holds for this content: its name in the storage, or itself. */
  async keep(kind: string, content: string): Promise<string> {
    if (!this.store || !isBytes(kind) || REFERENCE.test(content)) return content;
    const bytes = Buffer.from(content, "base64");
    const hash = createHash("sha256").update(bytes).digest("hex");
    // The same bytes have the same name, so a file saved twice is kept once.
    if (!this.kept.has(hash) && !(await this.store.get(key(hash)))) await this.store.put(key(hash), bytes);
    this.remember(hash, content);
    return `blob:sha256:${hash}`;
  }

  /** The base64 of what the database holds for an image or a file. */
  async whole(kind: string | null, content: string): Promise<string>;
  async whole(kind: string | null, content: string | null | undefined): Promise<string | null | undefined>;
  async whole(kind: string | null, content: string | null | undefined): Promise<string | null | undefined> {
    if (typeof content !== "string" || !isBytes(kind) || !REFERENCE.test(content)) return content;
    const hash = content.slice("blob:sha256:".length);
    const known = this.kept.get(hash);
    if (known !== undefined) return known;
    if (!this.store) throw new WikiError(502, "This file is in a storage of files, and the wiki has none now. Set FILES_URL as it was.");
    const bytes = await this.store.get(key(hash));
    if (!bytes) throw new WikiError(502, `The storage of files at ${this.store.name} does not have this file any more.`);
    if (createHash("sha256").update(bytes).digest("hex") !== hash) throw new WikiError(502, `The storage of files at ${this.store.name} gave other bytes for this file.`);
    return this.remember(hash, bytes.toString("base64"));
  }

  /** Rows as the database gave them, with the base64 back in the named fields. */
  async rows<T extends Record<string, unknown>>(rows: T[], ...fields: (keyof T)[]): Promise<T[]> {
    for (const row of rows) {
      const kind = typeof row.kind === "string" ? row.kind : kindOf(String(row.path ?? ""));
      if (!isBytes(kind)) continue;
      for (const field of fields) row[field] = (await this.whole(kind, row[field] as string | null)) as T[keyof T];
    }
    return rows;
  }

  private remember(hash: string, content: string): string {
    if (!this.kept.has(hash)) {
      this.kept.set(hash, content);
      this.size += content.length;
      for (const [oldest, value] of this.kept) {
        if (this.size <= MOST_KEPT) break;
        this.kept.delete(oldest);
        this.size -= value.length;
      }
    }
    return content;
  }
}

const key = (hash: string): string => `sha256/${hash.slice(0, 2)}/${hash}`;
