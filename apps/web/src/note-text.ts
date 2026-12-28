// Local, literal rendering. Notes never load remote images, resolve wiki links or evaluate HTML.
export type NoteBlock = { kind: "code" | "heading" | "bullet" | "task" | "done" | "text"; text: string };

export function blocks(body: string): NoteBlock[] {
  const result: NoteBlock[] = [];
  let code: string[] | null = null;
  for (const line of body.split(/\r?\n/)) {
    if (code) {
      if (line.trimEnd() === "```") {
        result.push({ kind: "code", text: code.join("\n") });
        code = null;
      } else code.push(line);
    } else if (/^```[\w.+-]*\s*$/.test(line)) code = [];
    else if (/^#{1,3} /.test(line)) result.push({ kind: "heading", text: line.slice(line.indexOf(" ") + 1) });
    else if (/^- \[[ xX]\] /.test(line)) result.push({ kind: line[3] === " " ? "task" : "done", text: line.slice(6) });
    else if (line.startsWith("- ")) result.push({ kind: "bullet", text: line.slice(2) });
    else result.push({ kind: "text", text: line });
  }
  if (code) result.push({ kind: "code", text: code.join("\n") });
  return result;
}

export function insertBlock(text: string, from: number, to: number, prefix: string) {
  const before = text.slice(0, from);
  const after = text.slice(to);
  const open = (before && !before.endsWith("\n") ? "\n" : "") + prefix;
  const close = prefix === "```\n" ? "\n```" + (after && !after.startsWith("\n") ? "\n" : "") : "";
  const selected = text.slice(from, to);
  const content = close ? selected : selected.split("\n").join("\n" + prefix);
  const value = before + open + content + close + after;
  return { value, caret: from + open.length + content.length };
}
