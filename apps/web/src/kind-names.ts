import { KINDS, type Kind } from "@lonely-wiki/core/kinds";

export const kindName = (kind: Kind): string => KINDS.find((info) => info.kind === kind)?.label ?? kind;
/** A relation as words: `depends-on` reads "depends on". */
export const relationName = (relation: string): string =>
  relation === "links" ? "Links" : relation === "embeds" ? "Embeds" : relation.replace(/[-_]+/g, " ").replace(/^./, (first) => first.toUpperCase());
