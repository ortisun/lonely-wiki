import type { Kind } from "@wiki-pp/core/kinds";
import { structuredPatch } from "diff";
import { useMemo } from "react";

import { changedDiagrams, withoutDrawings } from "./diagrams/blocks.ts";
import { DiagramView } from "./diagrams/view.tsx";
import { kindName } from "./kind-names.ts";
import { plural, t } from "./words.ts";

/**
 * Two versions of a document: the lines of a text, and the two drawings of a diagram. A page
 * shows its lines, and before them the two drawings of each diagram of its text that changed.
 */
export function Compare({ kind, path, title, before, after }: { kind: Kind; path: string; title: string; before: string | null; after: string | null }) {
  if (before === after) return <p className="quiet">{t("The content is the same.")}</p>;
  if (kind === "page") return <Page path={path} before={before ?? ""} after={after ?? ""} />;
  const text = kind === "lonely-chart" || kind === "mermaid";
  return (
    <>
      <div className={before !== null && after !== null ? "two-sides" : ""}>
        {before !== null && <figure><figcaption>{t("Before")}</figcaption><DiagramView kind={kind} path={path} title={t("{title}, before", { title })} content={before} links={[]} /></figure>}
        {after !== null && <figure><figcaption>{before === null ? t("New") : t("After")}</figcaption><DiagramView kind={kind} path={path} title={t("{title}, after", { title })} content={after} links={[]} /></figure>}
      </div>
      {text && <Lines before={before ?? ""} after={after ?? ""} />}
    </>
  );
}

/**
 * Two versions of a page. A diagram written in its text is compared as a diagram: its two
 * drawings side by side. In the lines, a drawing in JSON or XML is one line that says its kind
 * and its size, so that a drawing that changed does not bury the lines of the page under its
 * own. A Mermaid diagram and a story are text, and their lines are compared with the page's.
 */
function Page({ path, before, after }: { path: string; before: string; after: string }) {
  const changed = useMemo(() => changedDiagrams(before, after), [before, after]);
  const lines = useMemo(() => withoutDrawings(before, after), [before, after]);
  const drawing = (line: string): string | null => {
    const found = lines.drawing(line);
    return found && `${kindName(found.kind)}, ${plural(found.lines, "{count} line", "{count} lines")}`;
  };
  return (
    <>
      {changed.map(({ kind, before: was, after: now }, index) => (
        <section key={index} className="changed-diagram" aria-label={kindName(kind)}>
          <div className={was !== null && now !== null ? "two-sides" : ""}>
            {was !== null && <figure><figcaption>{now === null ? t("{kind}, removed", { kind: kindName(kind) }) : t("{kind}, before", { kind: kindName(kind) })}</figcaption>
              <DiagramView kind={kind} path={path} title={t("{title}, before", { title: kindName(kind) })} content={was} links={[]} /></figure>}
            {now !== null && <figure><figcaption>{was === null ? t("{kind}, new", { kind: kindName(kind) }) : t("{kind}, after", { kind: kindName(kind) })}</figcaption>
              <DiagramView kind={kind} path={path} title={t("{title}, after", { title: kindName(kind) })} content={now} links={[]} /></figure>}
          </div>
        </section>
      ))}
      {lines.before === lines.after ? null : <Lines before={lines.before} after={lines.after} drawing={drawing} />}
    </>
  );
}

export function Lines({ before, after, drawing }: { before: string; after: string; drawing?: (line: string) => string | null }) {
  const { hunks } = structuredPatch("", "", before, after, "", "", { context: 3 });
  return (
    <div className="diff" role="group" aria-label={t("Changed lines")}>
      {hunks.map((hunk) => (
        <table key={`${hunk.oldStart}:${hunk.newStart}`}>
          <tbody>{hunk.lines.filter((line) => !line.startsWith("\\")).map((line, index) => {
            const sign = line[0] === "+" ? "added" : line[0] === "-" ? "removed" : "same";
            const drawn = drawing?.(line.slice(1)) ?? null;
            return <tr key={index} className={sign}><td className="sign">{line[0] === " " ? "" : line[0]}</td>{drawn === null ? <td>{line.slice(1) || " "}</td> : <td className="drawing-line">{drawn}</td>}</tr>;
          })}</tbody>
        </table>
      ))}
    </div>
  );
}
