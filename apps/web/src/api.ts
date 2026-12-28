import type { Kind } from "@lonely-wiki/core/kinds";

import { t } from "./words.ts";

export interface Me {
  name: string;
  role: string;
  /** Someone who reads a public wiki without signing in. */
  visitor: boolean;
  email: string | null;
  has_password: boolean;
  /** Whether the wiki asks for a code of an authenticator app after the password, and how many recovery codes are left. */
  second_factor: boolean;
  recovery_codes: number;
  can: { propose: boolean; publish: boolean; manage: boolean; comment: boolean };
  drawio: string | null;
  stories: boolean;
  /** Whether the installation has a model for the search by meaning. */
  meaning: boolean;
  /** Whether this person may ask an index of papers for works to cite. */
  sources: boolean;
  features: { mcp: boolean; chat: boolean };
  /** Whether people sign in with an identity provider. */
  provider: boolean;
  /** Whether the installation sends email, and whether this person wants it for what they follow. */
  sends_mail: boolean;
  mail: "each" | "off";
  /** The language of the messages of the wiki to this person. */
  language: "en" | "pt";
  /** What the owner made of the wiki: its name, its logo and the links of the sidebar that this reader may open. */
  wiki: { name: string; logo: string | null; menu: MenuLink[] };
}
/** A link of the menu of the owner: to a document of the wiki, or to an outside address. */
export type MenuLink = { label: string; path: string; kind: Kind } | { label: string; url: string };
/** What the owner edits in Settings, with what is wrong with each choice. */
export interface WikiSettings {
  name: string;
  /** The image chosen as the logo, and why it is not shown: its folder is closed, or it was deleted. */
  logo: { path: string; problem: "closed" | "gone" | null } | null;
  menu: { label: string; to: string; missing: boolean }[];
  /** The images of the wiki. One in a closed folder cannot be the logo. */
  images: { path: string; closed: boolean }[];
  limits: { name: number; links: number; label: number };
}
/** What a person was told: someone changed, proposed, decided or commented something they follow. */
export interface Notice {
  id: number;
  kind: "change" | "review" | "approved" | "rejected" | "comment" | "reply" | "mention";
  created_at: string;
  read: boolean;
  path: string | null;
  title: string | null;
  /** How many other documents of the same change the person follows. */
  more: number;
  change_id: number | null;
  message: string | null;
  note: string | null;
  /** The start of the comment, for a notice about one. */
  text: string | null;
  by: string;
}
/** What a person follows. A folder ends with `/`, and the empty one is the whole wiki. */
export interface Following { documents: { id: number; path: string; title: string }[]; folders: string[] }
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
  /** Whether a rule lets only some read the document, and whether one lets only some change it. Null for a visitor. */
  limits: { read: boolean; write: boolean } | null;
  /** Whether the reader follows the document itself, and the nearest folder they follow that holds it. */
  follows: { document: boolean; folder: string | null };
  /** How many times it was opened in the last thirty days. Null for a visitor. */
  views: number | null;
  /** The day by which someone reads a page again, as `2027-03-01`, when the page names one. */
  review_on: string | null;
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
  /** A document of the change that only some people change, when whoever reads is not one of them. */
  protected?: string | null;
}
export interface ChangeEdit {
  base_revision_id: number | null;
  id: number; action: "write" | "delete"; path: string; new_path: string | null; kind: Kind;
  before: string | null; after: string | null; merged: boolean; problems: string[]; warnings: string[];
}
/** Some words of a page, and the words around them that tell them from the same words elsewhere. */
export interface Passage { quote: string; prefix: string; suffix: string }
/** What a person highlighted, and the note about it. `found` says whether the words are still in the page. */
export interface Highlight extends Passage { id: number; note: string; created_at: string; found: boolean }
/** The highlights of the reader in a page, and the passages that at least `least` people highlighted. */
export interface Highlighted { mine: Highlight[]; popular: (Passage & { people: number })[]; least: number }
export interface HighlightedDocument { path: string; title: string; highlights: { id: number; quote: string; note: string; created_at: string }[] }
export interface Comment {
  id: number; parent: number | null; author: string; author_kind: "person" | "agent"; text: string; html: string; created_at: string;
  /** The words of the page that the conversation is about, on its first comment. */
  passage: Passage | null;
  resolved_by: string | null; resolved_at: string | null; may_resolve: boolean; may_remove: boolean;
}
export interface EditReport { path: string; does: "create" | "edit" | "move" | "delete" | "nothing"; problems: string[]; warnings: string[]; conflict?: number; merged?: boolean }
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
/**
 * Deletes as a person leaves a screen or closes the page: the request is kept alive by the
 * browser after the page is gone, and its answer is not waited for.
 */
export const removeOnLeave = (path: string): void => {
  void fetch(`/api${path}`, { method: "DELETE", headers: { "content-type": "application/json" }, body: "{}", keepalive: true }).catch(() => undefined);
};
export const query = (path: string, values: Record<string, string>) => `${path}?${new URLSearchParams(values)}`;
export const submit = (message: string, edits: Edit[], publish: boolean, move_revision?: number) =>
  post<{ id: number; status: string; merged: string[] }>("/changes", { message, edits, publish, move_revision });
