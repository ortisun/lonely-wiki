// What makes a wiki its people's: the name and the logo that replace "lonely-wiki" on the
// screens, and the menu that the owner writes for the sidebar. The sign-in page shows the name
// and the logo to someone who is not signed in, so both are public by nature. The logo is a
// document of the wiki, and it is public only as a visitor would see it: never from a closed
// folder, never a deleted one, never a version before the current one.
import { IMAGE_TYPES, type Kind, extensionOf } from "@lonely-wiki/core";

import type { Db } from "./db.ts";
import { WikiError } from "./errors.ts";
import type { View } from "./view.ts";

export const MAX_NAME = 60;
export const MAX_LINKS = 12;
export const MAX_LABEL = 40;
const MAX_ADDRESS = 500;

/** A link of the menu as a reader gets it: to a document they read, or to an outside address. */
export type MenuLink = { label: string; path: string; kind: Kind } | { label: string; url: string };

/** A link as it is kept. A document is kept by its number, so the link follows it when it moves. */
type KeptLink = { label: string; document: number } | { label: string; url: string };

/** Why the image that was chosen as the logo is not shown. */
export type LogoProblem = "closed" | "gone";

interface Found { id: number; path: string; kind: Kind; deleted: boolean; revision: number }

export class Settings {
  private readonly db: Db;

  constructor(db: Db) {
    this.db = db;
  }

  private async kept(): Promise<{ name: string; logo: number | null; menu: KeptLink[] }> {
    const rows = await this.db.query<{ key: string; value: string }>("select key, value from settings where key in ('name', 'logo', 'menu')");
    const value = (key: string) => rows.find((row) => row.key === key)?.value ?? "";
    return { name: value("name"), logo: Number(value("logo")) || null, menu: value("menu") ? JSON.parse(value("menu")) as KeptLink[] : [] };
  }

  private async documents(ids: readonly number[]): Promise<Map<number, Found>> {
    if (!ids.length) return new Map();
    const rows = await this.db.query<Found>("select id, path, kind, deleted, current_revision_id as revision from documents where id = any($1)", [ids]);
    return new Map(rows.map((row) => [row.id, row]));
  }

  /** The image chosen as the logo, and why it is not shown when it is not. `open` is the wiki as a visitor sees it. */
  private async chosen(id: number | null, open: View): Promise<{ image: Found; problem: LogoProblem | null } | null> {
    const image = id === null ? undefined : (await this.documents([id])).get(id);
    if (!image) return null;
    const problem = image.deleted || image.kind !== "image" ? "gone" : open.sees(image.path) ? null : "closed";
    return { image, problem };
  }

  /** The name and the address of the logo, for every screen: the sign-in page too. */
  async brand(open: View): Promise<{ name: string; logo: string | null }> {
    const { name, logo } = await this.kept();
    const chosen = await this.chosen(logo, open);
    // The version is in the address, so a browser asks again when the image changes.
    return { name, logo: chosen && !chosen.problem ? `/logo?v=${chosen.image.revision}` : null };
  }

  /** The bytes of the logo, for anyone. Null when there is none to show. */
  async logo(open: View): Promise<{ type: string; bytes: Buffer; revision: number } | null> {
    const chosen = await this.chosen((await this.kept()).logo, open);
    const type = chosen && IMAGE_TYPES[extensionOf(chosen.image.path)];
    if (!chosen || chosen.problem || !type) return null;
    // Read as a visitor reads: the view refuses a closed folder and any version but the current one.
    const revision = await open.revision(chosen.image.revision).catch(() => null);
    return revision ? { type, bytes: Buffer.from(revision.content, "base64"), revision: chosen.image.revision } : null;
  }

  /** What the shell shows to one reader: a link to a document they do not read is left out. */
  async shown(view: View, open: View): Promise<{ name: string; logo: string | null; menu: MenuLink[] }> {
    const [brand, { menu }] = await Promise.all([this.brand(open), this.kept()]);
    const documents = await this.documents(menu.flatMap((link) => ("document" in link ? [link.document] : [])));
    return {
      ...brand,
      menu: menu.flatMap((link): MenuLink[] => {
        if ("url" in link) return [link];
        const document = documents.get(link.document);
        return document && !document.deleted && view.sees(document.path) ? [{ label: link.label, path: document.path, kind: document.kind }] : [];
      }),
    };
  }

  /** What the screen of the owner edits, with what is wrong with each choice. */
  async forOwner(view: View, open: View) {
    const { name, logo, menu } = await this.kept();
    const [chosen, documents, list] = await Promise.all([
      this.chosen(logo, open), this.documents(menu.flatMap((link) => ("document" in link ? [link.document] : []))), view.list(),
    ]);
    return {
      name,
      logo: chosen ? { path: chosen.image.path, problem: chosen.problem } : null,
      menu: menu.map((link) => {
        if ("url" in link) return { label: link.label, to: link.url, missing: false };
        const document = documents.get(link.document);
        return { label: link.label, to: document?.path ?? "", missing: !document || document.deleted };
      }),
      /** The images that may be the logo, and the ones that may not because their folder is closed. */
      images: list.filter((one) => one.kind === "image").map((one) => ({ path: one.path, closed: !open.sees(one.path) })),
      limits: { name: MAX_NAME, links: MAX_LINKS, label: MAX_LABEL },
    };
  }

  /** Check every value again, then keep all of them or none. `view` is the wiki as the owner sees it. */
  async save(input: { name: string; logo: string | null; menu: readonly { label: string; to: string }[] }, view: View, open: View): Promise<void> {
    const name = input.name.normalize("NFC").replace(/\s+/g, " ").trim();
    if (name.length > MAX_NAME) throw new WikiError(400, `The name of the wiki has at most ${MAX_NAME} characters. This one has ${name.length}.`);

    let logo: number | null = null;
    if (input.logo !== null && input.logo.trim()) {
      const image = await view.read(input.logo.trim()).catch(() => null);
      if (!image || image.deleted) throw new WikiError(400, `There is no document at \`${input.logo}\` to be the logo.`);
      if (image.kind !== "image") throw new WikiError(400, `\`${image.path}\` is not an image. The logo is a document that ends in ${Object.keys(IMAGE_TYPES).join(", ")}.`);
      if (!open.sees(image.path)) {
        throw new WikiError(400, `\`${image.path}\` is in a closed folder, and the sign-in page shows the logo to everyone. Choose an image outside it, or open the folder in Access.`);
      }
      logo = image.id as number;
    }

    if (input.menu.length > MAX_LINKS) throw new WikiError(400, `The menu has at most ${MAX_LINKS} links, so that the sidebar stays a sidebar. This one has ${input.menu.length}.`);
    const menu: KeptLink[] = [];
    for (const [index, link] of input.menu.entries()) {
      const label = link.label.normalize("NFC").replace(/\s+/g, " ").trim();
      if (!label) throw new WikiError(400, `Link ${index + 1} needs a label.`);
      if (label.length > MAX_LABEL) throw new WikiError(400, `The label of link ${index + 1} has at most ${MAX_LABEL} characters. This one has ${label.length}.`);
      const which = `Link ${index + 1}, ${label}`;
      const to = link.to.trim();
      if (!to) throw new WikiError(400, `${which}: it needs a document or an outside address.`);
      // A path of the wiki has no colon, so anything with a scheme is an outside address.
      if (/^[a-z][a-z0-9+.-]*:/i.test(to)) menu.push({ label, url: outside(to, which) });
      else {
        const document = await view.read(to).catch(() => null);
        if (!document || document.deleted) throw new WikiError(400, `${which}: there is no document at \`${to}\`. An outside address starts with \`https://\`.`);
        menu.push({ label, document: document.id as number });
      }
    }

    await this.db.transaction(async (tx) => {
      for (const [key, value] of [["name", name], ["logo", logo === null ? "" : String(logo)], ["menu", JSON.stringify(menu)]] as const) {
        await tx.query("insert into settings (key, value) values ($1, $2) on conflict (key) do update set value = excluded.value", [key, value]);
      }
    });
  }
}

/** An outside address as the menu keeps it: over HTTPS, with a host, and with nobody's password in it. */
function outside(input: string, which: string): string {
  if (!/^https:\/\//i.test(input)) throw new WikiError(400, `${which}: an outside address starts with \`https://\`.`);
  if (input.length > MAX_ADDRESS) throw new WikiError(400, `${which}: the address has at most ${MAX_ADDRESS} characters.`);
  let address: URL;
  try {
    address = new URL(input);
  } catch {
    throw new WikiError(400, `${which}: \`${input}\` is not an address.`);
  }
  if (address.protocol !== "https:" || !address.hostname) throw new WikiError(400, `${which}: \`${input}\` is not an address.`);
  if (address.username || address.password) throw new WikiError(400, `${which}: the address carries a user or a password, and the menu is shown to every reader. Take them out.`);
  return address.href;
}
