import type { Kind } from "@lonely-wiki/core/kinds";

import { t } from "./words.ts";

export interface Me {
  name: string;
  role: string;
  /** Someone who reads a public wiki without signing in. */
  visitor: boolean;
  email: string | null;
  has_password: boolean;
  can: { propose: boolean; publish: boolean; manage: boolean; comment: boolean };
  drawio: string | null;
  stories: boolean;
  /** Whether the installation has a model for the search by meaning. */
  meaning: boolean;
  /** Whether people sign in with an identity provider. */
  provider: boolean;
}
export interface DocumentEntry { id: number; path: string; kind: Kind; title: string; tags: string[]; updated_at: string; author: string; current_revision_id: number }
export interface OutgoingLink { target: string; relation: string; path: string | null; title: string | null; kind: Kind | null }
export interface Backlink { path: string; title: string; kind: Kind; relations: string[] }
export interface WikiDocument extends Omit<DocumentEntry, "current_revision_id"> {
  deleted: boolean;
  revision: number;
  content: string;
  message: string;
  links: OutgoingLink[];
  backlinks: Backlink[];
  may_publish: boolean;
  /** Who wrote the document first, and when. */
  created_at: string;
  created_by: string;
  created_by_kind: "person" | "agent";
  /** How many versions the reader may see. Null for a visitor, who sees only the current one. */
  revisions: number | null;
  html?: string;
  headings?: { level: number; text: string; id: string }[];
}
export interface Revision {
  id: number; action: "write" | "delete"; path: string; title: string; created_at: string; change: number; message: string;
  author: string; author_kind: "person" | "agent"; approved_by: string | null;
}
export interface FullRevision { id: number; action: string; path: string; kind: Kind; content: string; created_at: string; author: string; message: string }
export interface Change {
  id: number; status: "proposed" | "published" | "rejected"; message: string; created_at: string; decided_at: string | null;
  note: string; author: string; author_kind: "person" | "agent"; decided_by: string | null; paths: string[];
  /** How many documents of the change are in folders closed to whoever reads. */
  closed?: number;
}
export interface ChangeEdit {
  id: number; action: "write" | "delete"; path: string; new_path: string | null; kind: Kind;
  before: string | null; after: string | null; merged: boolean; problems: string[]; warnings: string[];
}
export interface Comment {
  id: number; parent: number | null; author: string; author_kind: "person" | "agent"; text: string; html: string; created_at: string;
  resolved_by: string | null; resolved_at: string | null; may_resolve: boolean; may_remove: boolean;
}
export interface EditReport { path: string; does: "create" | "edit" | "move" | "delete" | "nothing"; problems: string[]; warnings: string[]; conflict?: number }
export interface Edit { action: "write" | "delete"; path: string; new_path?: string; content?: string; base_revision?: number | null }
export interface Found { path: string; title: string; kind: Kind; tags: string[]; revision: number; snippet: string }
export interface Graph { nodes: { id: number; path: string; title: string; kind: Kind }[]; edges: { from: number; to: number; relation: string }[] }
export type Story = { state: "ready"; hash: string; diagnostics: string } | { state: "refused" | "unchecked"; diagnostics: string };

export class ApiError extends Error {
  readonly status: number;
  readonly details: unknown;
  constructor(status: number, message: string, details?: unknown) {
    super(message);
    this.status = status;
    this.details = details;
  }
}

async function request<T>(method: string, path: string, body?: unknown): Promise<T> {
  let response: Response;
  try {
    response = await fetch(`/api${path}`, {
      method,
      ...(method === "GET" ? {} : { headers: { "content-type": "application/json" }, body: JSON.stringify(body ?? {}) }),
    });
  } catch {
    throw new ApiError(0, t("The wiki does not answer. Check that its server is running, then try again."));
  }
  const answer = (await response.json().catch(() => null)) as { error?: string; details?: unknown } | null;
  if (!response.ok) throw new ApiError(response.status, answer?.error ?? t("The wiki answered {status}.", { status: response.status }), answer?.details);
  return answer as T;
}

export const get = <T>(path: string) => request<T>("GET", path);
export const post = <T>(path: string, body?: unknown) => request<T>("POST", path, body);
export const remove = <T>(path: string) => request<T>("DELETE", path);
export const query = (path: string, values: Record<string, string>) => `${path}?${new URLSearchParams(values)}`;
export const submit = (message: string, edits: Edit[], publish: boolean) =>
  post<{ id: number; status: string; merged: string[] }>("/changes", { message, edits, publish });
