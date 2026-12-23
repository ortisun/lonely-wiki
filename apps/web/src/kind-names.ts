import type { Kind } from "@lonely-wiki/core/kinds";

import { t } from "./words.ts";

// The names that `KINDS` of the core gives in English, each one a sentence of the screens. A
// test holds the two lists together: in English, `kindName` answers the label of the core.
const KIND_NAMES: Readonly<Record<Kind, string>> = {
  page: t("Page"),
  "lonely-chart": t("lonely-chart story"),
  excalidraw: t("Excalidraw drawing"),
  drawio: t("draw.io diagram"),
  bpmn: t("BPMN process"),
  mermaid: t("Mermaid diagram"),
  image: t("Image"),
  file: t("File"),
};

export const kindName = (kind: Kind): string => KIND_NAMES[kind] ?? kind;

// The relations that the wiki finds by itself. The others carry the name that their author gave.
const RELATION_NAMES: Readonly<Record<string, string>> = { links: t("Links"), embeds: t("Embeds"), draws: t("Draws") };

/** A relation as words: `depends-on` reads "depends on". */
export const relationName = (relation: string): string =>
  (Object.hasOwn(RELATION_NAMES, relation) ? RELATION_NAMES[relation] : undefined) ?? relation.replace(/[-_]+/g, " ").replace(/^./, (first) => first.toUpperCase());

const ROLE_NAMES: Readonly<Record<string, string>> = { owner: t("owner"), editor: t("editor"), proposer: t("proposer"), reader: t("reader") };

/** A role as the server names it, in the language of the screens. */
export const roleName = (role: string): string => (Object.hasOwn(ROLE_NAMES, role) ? ROLE_NAMES[role] : undefined) ?? role;

/** The mark after the name of whoever is an agent and not a person. */
export const agentMark = (kind: "person" | "agent"): string => (kind === "agent" ? ` ${t("(agent)")}` : "");
