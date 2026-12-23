import { readFileSync, readdirSync } from "node:fs";
import { join, relative, sep } from "node:path";
import { isBytes, kindOf } from "@lonely-wiki/core";

import type { Principals } from "./principals.ts";
import type { EditInput, Wiki } from "./wiki.ts";

const folder = join(import.meta.dirname, "../../../examples/payments");

export const exampleEdits = (): EditInput[] =>
  readdirSync(folder, { recursive: true, withFileTypes: true })
    .filter((entry) => entry.isFile() && kindOf(entry.name))
    .map((entry) => join(entry.parentPath, entry.name)).sort()
    .map((file) => ({
      action: "write", path: relative(folder, file).split(sep).join("/"),
      // An image or a file goes as its bytes, as the screens send it.
      content: isBytes(kindOf(file)) ? readFileSync(file).toString("base64") : readFileSync(file, "utf8"),
    }));

/** Fill an empty wiki with the example, and leave one proposal of an agent to review. */
export async function fill(wiki: Wiki, principals: Principals): Promise<void> {
  if ((await wiki.changes()).length) return;
  const [owner] = await wiki.db.query("select id, name, kind, role, publish_under, '{}'::text[] as protected from principals where role = 'owner' limit 1");
  const { principal: agent } = await principals.create({ name: "example-agent", kind: "agent", role: "proposer" });
  await wiki.submit(owner as never, { message: "Add the example about card payments", publish: true, edits: exampleEdits() });
  const page = await wiki.read("concepts/Authorization.md");
  await wiki.submit(agent, {
    message: "Explain what happens when the issuer does not answer",
    publish: false,
    edits: [{
      action: "write", path: page.path, base_revision: page.revision,
      content: `${page.content.trimEnd()}\n\n## When the issuer does not answer\n\nThe network can decide in its place, within limits the issuer set before. The decision is sent to the issuer later, so the [[Settlement]] still matches.\n`,
    }],
  });
}
