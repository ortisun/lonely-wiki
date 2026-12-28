import { useState } from "react";

import { type Change, type ChangeEdit, type Me, post } from "./api.ts";
import { Compare } from "./compare.tsx";
import { useAction, useApi, useTitle, when } from "./hooks.ts";
import { agentMark } from "./kind-names.ts";
import { coversReferences } from "./move-plan.ts";
import { previewMoves } from "./move.tsx";
import { historyUrl, pageUrl } from "./router.tsx";
import { plural, rich, t } from "./words.ts";

const STATUS = { proposed: t("Waiting for review"), published: t("Published"), rejected: t("Rejected") } as const;

export function ChangesScreen({ status }: { status: "proposed" | null }) {
  const { data, error } = useApi<Change[]>(status ? `/changes?status=${status}` : "/changes");
  const title = status ? t("Waiting for review") : t("Recent changes");
  useTitle(title);
  return (
    <main className="screen wide-screen">
      <h1>{title}</h1>
      {error && <p className="problem" role="alert">{error.message}</p>}
      {data?.length === 0 && (status
        ? <p>{t("No proposal is waiting. Proposals come from agents, and from people who may not publish.")}</p>
        : <p>{rich("The wiki is empty. <link>Write the first page</link>.", { link: (words) => <a href="/new">{words}</a> })}</p>)}
      <ul className="changes">{data?.map((change) => (
        <li key={change.id}>
          <a href={`/changes/${change.id}`}>{change.message}</a>
          <p className="quiet">
            {change.author}{agentMark(change.author_kind)}, {when(change.created_at)}
            {!status && change.status !== "published" && <>, <strong>{STATUS[change.status].toLowerCase()}</strong></>}
          </p>
          <p className="paths">{change.paths.slice(0, 6).map((path) => <code key={path}>{path}</code>)}{change.paths.length > 6 && <span className="quiet">{t("and {count} more", { count: change.paths.length - 6 })}</span>}</p>
        </li>
      ))}</ul>
    </main>
  );
}

export function ChangeScreen({ id, me, onChanged }: { id: string; me: Me; onChanged: () => void }) {
  const { data: change, error, reload } = useApi<Change & { edits: ChangeEdit[] }>(`/changes/${id}`);
  const [note, setNote] = useState("");
  const { busy, error: failure, run } = useAction();
  useTitle(change?.message ?? t("Change {id}", { id }));
  if (error) return <main className="screen"><h1>{t("The change could not be loaded")}</h1><p>{error.message}</p></main>;
  if (!change) return <main className="screen"><p className="quiet">{t("Loading the change…")}</p></main>;
  const decide = (decision: "approve" | "reject") => run(async () => {
    try {
      let move_revision: number | undefined;
      if (decision === "approve") {
        const moves = change.edits.flatMap((edit) => edit.new_path && edit.base_revision_id ?
          [{ path: edit.path, new_path: edit.new_path, base_revision: edit.base_revision_id }] : []);
        if (moves.length) {
          const plan = await previewMoves(moves);
          if (!coversReferences(plan, change.edits)) {
            throw new Error(t("References changed while this move was waiting for review. Request a new proposal before publishing."));
          }
          move_revision = plan.move_revision;
        }
      }
      await post(`/changes/${id}/${decision}`, { note, move_revision });
    } finally {
      reload();
      onChanged();
    }
  });
  const blocked = change.edits.some((edit) => edit.problems.length > 0);
  return (
    <main className="screen wide-screen">
      <h1>{change.message}</h1>
      <p>
        <strong>{STATUS[change.status]}</strong>
        <span className="quiet">, {t("by {who}, {when}", { who: `${change.author}${agentMark(change.author_kind)}`, when: when(change.created_at) })}
          {change.decided_at && change.decided_by && change.decided_by !== change.author && `, ${t("decided by {who}, {when}", { who: change.decided_by, when: when(change.decided_at) })}`}</span>
      </p>
      {Boolean(change.closed) && <p className="notice">{plural(change.closed ?? 0,
        "One more document of this change is in a folder that is closed to you. Someone who reads all of it decides.",
        "{count} more documents of this change are in a folder that is closed to you. Someone who reads all of it decides.")}</p>}
      {change.status === "proposed" && me.can.publish && !change.closed && change.protected && (
        <p className="notice">{rich("Only some people change {path}. One of them decides this proposal.", { path: <code>{change.protected}</code> })}</p>)}
      {change.note && <blockquote>{change.note}</blockquote>}
      {change.status === "proposed" && me.can.publish && !change.closed && !change.protected && (
        <form className="panel" onSubmit={(event) => event.preventDefault()}>
          <label>{t("A note for {author}", { author: change.author })}<textarea rows={2} value={note} maxLength={2000} onChange={(event) => setNote(event.target.value)} /></label>
          <div className="actions">
            <button className="primary" disabled={busy || blocked} onClick={() => void decide("approve")}>{t("Approve and publish")}</button>
            <button disabled={busy} onClick={() => void decide("reject")}>{t("Reject")}</button>
          </div>
          {blocked && <p className="problem">{t("A problem below stops the publication. Reject it with a note, so the author proposes it again.")}</p>}
          {failure && <p className="problem" role="alert">{failure}</p>}
        </form>
      )}
      {change.edits.map((edit) => {
        const path = edit.new_path ?? edit.path;
        const where = change.status === "published" ? <a href={edit.action === "delete" ? historyUrl(path) : pageUrl(path)}>{path}</a> : path;
        return (
          <section className="edit" key={edit.id}>
            <h2>
              {edit.action === "delete" ? rich("Delete {path}", { path: where })
                : edit.before === null ? rich("Create {path}", { path: where })
                  : edit.new_path ? rich("Move {path} <quiet>from {old}</quiet>", { path: where, old: edit.path, quiet: (words) => <span className="quiet">{words}</span> })
                    : rich("Edit {path}", { path: where })}
            </h2>
            {edit.merged && <p className="notice">{change.status === "proposed"
              ? t("The page changed while this was written. The two touch different lines, so both stay. Below is what this one would change.")
              : t("The page changed while this was written. The two touch different lines, so both stay. Below is what this one changed.")}</p>}
            {edit.problems.map((problem) => <pre className="problem" key={problem}>{problem}</pre>)}
            {edit.warnings.map((warning) => <p className="warning" key={warning}>{warning.split("`").map((piece, index) => (index % 2 ? <code key={index}>{piece}</code> : piece))}</p>)}
            <Compare kind={edit.kind} path={path} title={path} before={edit.before} after={edit.after} />
          </section>
        );
      })}
    </main>
  );
}
