import type { Kind } from "@lonely-wiki/core/kinds";
import { structuredPatch } from "diff";

import { DiagramView } from "./diagrams/view.tsx";
import { t } from "./words.ts";

/** Two versions of a document: the lines of a text, and the two drawings of a diagram. */
export function Compare({ kind, path, title, before, after }: { kind: Kind; path: string; title: string; before: string | null; after: string | null }) {
  if (before === after) return <p className="quiet">{t("The content is the same.")}</p>;
  const drawn = kind !== "page";
  const text = kind === "page" || kind === "lonely-chart" || kind === "mermaid";
  return (
    <>
      {drawn && (
        <div className={before !== null && after !== null ? "two-sides" : ""}>
          {before !== null && <figure><figcaption>{t("Before")}</figcaption><DiagramView kind={kind} path={path} title={t("{title}, before", { title })} content={before} links={[]} /></figure>}
          {after !== null && <figure><figcaption>{before === null ? t("New") : t("After")}</figcaption><DiagramView kind={kind} path={path} title={t("{title}, after", { title })} content={after} links={[]} /></figure>}
        </div>
      )}
      {text && <Lines before={before ?? ""} after={after ?? ""} />}
    </>
  );
}

function Lines({ before, after }: { before: string; after: string }) {
  const { hunks } = structuredPatch("", "", before, after, "", "", { context: 3 });
  return (
    <div className="diff" role="group" aria-label={t("Changed lines")}>
      {hunks.map((hunk) => (
        <table key={`${hunk.oldStart}:${hunk.newStart}`}>
          <tbody>{hunk.lines.filter((line) => !line.startsWith("\\")).map((line, index) => {
            const sign = line[0] === "+" ? "added" : line[0] === "-" ? "removed" : "same";
            return <tr key={index} className={sign}><td className="sign">{line[0] === " " ? "" : line[0]}</td><td>{line.slice(1) || " "}</td></tr>;
          })}</tbody>
        </table>
      ))}
    </div>
  );
}
