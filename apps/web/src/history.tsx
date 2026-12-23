import { useState } from "react";

import { type FullRevision, type Me, type Revision, type WikiDocument, post, query } from "./api.ts";
import { Compare } from "./compare.tsx";
import { useAction, useApi, useTitle, when } from "./hooks.ts";
import { agentMark } from "./kind-names.ts";
import { pageUrl, go } from "./router.tsx";
import { plural, rich, t } from "./words.ts";

export function HistoryScreen({ path, me, onChanged }: { path: string; me: Me; onChanged: () => void }) {
  const document = useApi<WikiDocument>(query("/document", { path }));
  const { data: revisions, error } = useApi<Revision[]>(query("/history", { path }));
  const [pair, setPair] = useState<[number, number] | null>(null);
  const [from, to] = pair ?? [revisions?.[1]?.id ?? 0, revisions?.[0]?.id ?? 0];
  const before = useApi<FullRevision>(from ? `/revisions/${from}` : null);
  const after = useApi<FullRevision>(to ? `/revisions/${to}` : null);
  const { busy, error: failure, run } = useAction();
  const title = document.data?.title ?? path;
  useTitle(t("History of {title}", { title }));
  if (error) return <main className="screen"><h1>{t("The history could not be loaded")}</h1><p>{error.message}</p></main>;
  if (!revisions) return <main className="screen"><p className="quiet">{t("Loading the history…")}</p></main>;
  const live = document.data && !document.data.deleted;
  const first = revisions.at(-1);
  const authors = [...new Set(revisions.map((one) => one.author))];
  const restore = (id: number) => run(async () => {
    await post(`/revisions/${id}/restore`);
    onChanged();
    go(pageUrl(path));
  });
  return (
    <main className="screen wide-screen">
      <h1>{rich("History of {title}", { title: live ? <a href={pageUrl(path)}>{title}</a> : title })}</h1>
      {first && (
        <p className="byline">
          <span>{rich("Created by {who}, {when}", { who: <><strong>{first.author}</strong>{agentMark(first.author_kind)}</>, when: when(first.created_at) })}</span>
          <span>{t("{revisions} by {authors}", { revisions: plural(revisions.length, "{count} revision", "{count} revisions"), authors: plural(authors.length, "one author", "{count} authors") })}</span>
        </p>
      )}
      <p className="quiet">{t("Choose two revisions to compare. Restoring one adds a revision, so nothing is lost.")}</p>
      {failure && <p className="problem" role="alert">{failure}</p>}
      <div className="scroll-x">
        <table className="list">
          <thead><tr><th>{t("Before")}</th><th>{t("After")}</th><th>{t("Change")}</th><th>{t("Author")}</th><th>{t("When")}</th><th><span className="hidden">{t("Restore")}</span></th></tr></thead>
          <tbody>{revisions.map((one, index) => (
            <tr key={one.id}>
              <td><input type="radio" name="before" aria-label={t("Compare from revision {id}", { id: one.id })} checked={from === one.id} disabled={one.id >= to} onChange={() => setPair([one.id, to])} /></td>
              <td><input type="radio" name="after" aria-label={t("Compare to revision {id}", { id: one.id })} checked={to === one.id} disabled={one.id <= from} onChange={() => setPair([from, one.id])} /></td>
              <td><a href={`/changes/${one.change}`}>{one.message}</a>{one.action === "delete" && <span className="quiet"> {t("(deleted)")}</span>}{one === first && <span className="tag">{t("Created")}</span>}</td>
              <td>{one.author}{one.author_kind === "agent" && <span className="quiet">{agentMark(one.author_kind)}</span>}{one.approved_by && <span className="quiet">, {t("approved by {name}", { name: one.approved_by })}</span>}</td>
              <td className="date">{when(one.created_at)}</td>
              <td>{me.can.publish && one.action === "write" && (index > 0 || !live) && <button disabled={busy} onClick={() => void restore(one.id)}>{t("Restore")}</button>}</td>
            </tr>
          ))}</tbody>
        </table>
      </div>
      {from > 0 && before.data && after.data && (
        <section>
          <h2>{t("From revision {from} to {to}", { from, to })}</h2>
          <Compare kind={after.data.kind} path={after.data.path} title={title} before={before.data.content} after={after.data.action === "delete" ? null : after.data.content} />
        </section>
      )}
      {revisions.length === 1 && <p className="quiet">{t("There is one revision, so there is nothing to compare yet.")}</p>}
    </main>
  );
}
