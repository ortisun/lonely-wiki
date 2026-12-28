// Change only the selected declaration and, if needed, add its import. Leave unfamiliar
// spellings, comments and everything outside the matched line in the author's hands.
export interface Change { from: number; to: number; insert: string }
interface Line { from: number; text: string }
export interface Target extends Line { kind: "action" | "appearance"; xml: boolean }

export function targets(source: string): Target[] {
  const xml = source.trimStart().startsWith("<");
  const found: Target[] = [];
  for (const match of source.matchAll(/^.+$/gm)) {
    const text = match[0];
    if (text.includes("<!--")) continue;
    const line = text.trimStart();
    const action = xml ? /^<(reveal|hide)\s+[^<>]*\/>\s*$/.test(line)
      : /^-\s+(reveal|hide):\s*(?:\{[^{}#]+\}|\[[\w, -]+\]|[\w.-]+)\s*(?:#.*)?$/.test(line);
    const appearance = xml ? /^<appearance\s+[^<>]*\b(shape|asset)="[\w.-]+"[^<>]*\/>\s*$/.test(line)
      : /^-\s+\{[^{}#]*\b(shape|asset):\s*[\w.-]+[^{}#]*\}\s*(?:#.*)?$/.test(line);
    if (action || appearance) found.push({ from: match.index, text, xml, kind: action ? "action" : "appearance" });
  }
  return found;
}

function replace(line: Line, insert: string): Change {
  return { from: line.from, to: line.from + line.text.length, insert };
}

export function effectChange(line: Target, motion: string, easing: string): Change {
  let text = line.text;
  if (!line.xml) {
    text = text.replace(/((?:reveal|hide):\s*)(\[[\w, -]+\]|[\w.-]+)/, "$1{target: $2}");
  }
  for (const [key, value] of [["motion", motion], ["easing", easing]] as const) {
    if (line.xml) {
      const field = new RegExp(`\\s+${key}="[^"]*"`);
      const attribute = value ? ` ${key}="${value}"` : "";
      text = field.test(text) ? text.replace(field, attribute) : text.replace("/>", attribute + "/>");
    } else {
      const field = new RegExp(`([,{]\\s*)${key}:\\s*[\\w-]+`);
      if (value) {
        text = field.test(text) ? text.replace(field, `$1${key}: ${value}`) : text.replace("}", `, ${key}: ${value}}`);
      } else {
        text = text.replace(new RegExp(`([{]\\s*)${key}:\\s*[\\w-]+,\\s*`), "$1")
          .replace(new RegExp(`,\\s*${key}:\\s*[\\w-]+`), "");
      }
    }
  }
  return replace(line, text);
}

/** Only touch the standard imports list. Reuse an existing alias wherever one was given. */
export function assetChanges(source: string, line: Target, set: string, id: string, version: string): Change[] | null {
  const name = "lonely-chart/" + set;
  const edits: Change[] = [];
  let alias = set;
  if (line.xml) {
    const existing = [...source.matchAll(/<import\s+[^<>]*\/>/g)].find(([tag]) => tag.includes(`assets="${name}"`));
    if (existing) alias = existing[0].match(/\bas="([\w-]+)"/)?.[1] ?? set;
    else {
      const end = source.indexOf("</imports>");
      const after = source.match(/<document\b[^<>]*\/>/);
      const entry = `<import assets="${name}" version="${version}"/>`;
      if (end >= 0) edits.push({ from: end, to: end, insert: `  ${entry}\n  ` });
      else if (after?.index !== undefined && !source.includes("<imports")) {
        const pos = after.index + after[0].length;
        edits.push({ from: pos, to: pos, insert: `\n  <imports>\n    ${entry}\n  </imports>` });
      } else return null;
    }
    edits.push(replace(line, line.text.replace(/\s(?:asset|shape)="[\w.-]+"/, ` asset="${alias}.${id}"`)));
  } else {
    const imports = /^imports:[ \t]*(?:#.*)?$/m.exec(source);
    const existing = source.split("\n").find((row) => row.trimStart().startsWith("-") &&
      new RegExp(`\\bassets:\\s*${name}(?=[,}\\s]|$)`).test(row));
    if (existing) {
      const tail = source.slice(source.indexOf(existing) + existing.length).match(/^(?:\n[ \t]{4,}[^\n]*)*/)?.[0] ?? "";
      alias = (existing + tail).match(/\bas:\s*([\w-]+)/)?.[1] ?? set;
    }
    else {
      const entry = `  - {assets: ${name}, version: ${version}}`;
      if (imports) {
        const pos = imports.index + imports[0].length;
        if (!/^\n  - /.test(source.slice(pos))) return null;
        edits.push({ from: pos, to: pos, insert: "\n" + entry });
      } else {
        const section = /^(?:model|views):/m.exec(source);
        if (!section || /^imports:/m.test(source)) return null;
        edits.push({ from: section.index, to: section.index, insert: `imports:\n${entry}\n\n` });
      }
    }
    edits.push(replace(line, line.text.replace(/([,{]\s*)(?:asset|shape):\s*[\w.-]+/, `$1asset: ${alias}.${id}`)));
  }
  return edits;
}

export const example = `lcl: 1.0
document: {id: handoff, title: "Salesforce → Jira"}
imports:
  - {assets: lonely-chart/brands, version: 0.1.0}
  - {assets: lonely-chart/stencils, version: 0.1.0}
  - {assets: lonely-chart/devicon, version: 0.1.0}
views:
  - id: route
    kind: canvas
    size: [960, 420]
    appearances:
      - {id: sales, asset: brands.salesforce, at: [110, 130], size: [140, 140], text: Salesforce}
      - {id: route-step, asset: stencils.chevron, at: [420, 140], size: [120, 120]}
      - {id: issue, asset: devicon.jira, at: [710, 130], size: [140, 140], text: Jira}
stories:
  - id: demo
    scenes:
      - id: handoff
        view: route
        actions:
          - reveal: {target: sales, motion: rise, duration: 900ms, easing: sine-out}
          - reveal: {target: route-step, motion: wipe-right, duration: 900ms}
          - reveal: {target: issue, motion: drop, duration: 900ms, easing: cubic-out}
          - wait: 1s
          - hide: {target: route-step, motion: iris, duration: 800ms}
`;
