import { useState } from "react";

import { type Change, type ChangeEdit, type Me, post } from "./api.ts";
import { Compare } from "./compare.tsx";
import { useAction, useApi, useTitle, when } from "./hooks.ts";
import { historyUrl, pageUrl } from "./router.tsx";

const STATUS = { proposed: "Waiting for review", published: "Published", rejected: "Rejected" } as const;

export function ChangesScreen({ status }: { status: "proposed" | null }) {
  const { data, error } = useApi<Change[]>(status ? `/changes?status=${status}` : "/changes");
  const title = status ? "Waiting for review" : "Recent changes";
  useTitle(title);
  return (
    <main className="screen wide-screen">
      <h1>{title}</h1>
      {error && <p className="problem" role="alert">{error.message}</p>}
      {data?.length === 0 && (status
        ? <p>No proposal is waiting. Proposals come from agents, and from people who may not publish.</p>
        : <p>The wiki is empty. <a href="/new">Write the first page</a>.</p>)}
      <ul className="changes">{data?.map((change) => (
        <li key={change.id}>
          <a href={`/changes/${change.id}`}>{change.message}</a>
          <p className="quiet">
            {change.author}{change.author_kind === "agent" && " (agent)"}, {when(change.created_at)}
            {!status && change.status !== "published" && <>, <strong>{STATUS[change.status].toLowerCase()}</strong></>}
          </p>
          <p className="paths">{change.paths.slice(0, 6).map((path) => <code key={path}>{path}</code>)}{change.paths.length > 6 && <span className="quiet">and {change.paths.length - 6} more</span>}</p>
        </li>
      ))}</ul>
    </main>
  );
}

export function ChangeScreen({ id, me, onChanged }: { id: string; me: Me; onChanged: () => void }) {
  const { data: change, error, reload } = useApi<Change & { edits: ChangeEdit[] }>(`/changes/${id}`);
  const [note, setNote] = useState("");
  const { busy, error: failure, run } = useAction();
  useTitle(change?.message ?? `Change ${id}`);
  if (error) return <main className="screen"><h1>The change could not be loaded</h1><p>{error.message}</p></main>;
  if (!change) return <main className="screen"><p className="quiet">Loading the change…</p></main>;
  const decide = (decision: "approve" | "reject") => run(async () => {
    try {
      await post(`/changes/${id}/${decision}`, { note });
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
        <span className="quiet">, by {change.author}{change.author_kind === "agent" && " (agent)"}, {when(change.created_at)}
          {change.decided_at && change.decided_by && change.decided_by !== change.author && `, decided by ${change.decided_by}, ${when(change.decided_at)}`}</span>
      </p>
      {Boolean(change.closed) && <p className="notice">{change.closed === 1 ? "One more document" : `${change.closed} more documents`} of this change {change.closed === 1 ? "is" : "are"} in a folder that is closed to you. Someone who reads all of it decides.</p>}
      {change.note && <blockquote>{change.note}</blockquote>}
      {change.status === "proposed" && me.can.publish && !change.closed && (
        <form className="panel" onSubmit={(event) => event.preventDefault()}>
          <label>A note for {change.author}<textarea rows={2} value={note} maxLength={2000} onChange={(event) => setNote(event.target.value)} /></label>
          <div className="actions">
            <button className="primary" disabled={busy || blocked} onClick={() => void decide("approve")}>Approve and publish</button>
            <button disabled={busy} onClick={() => void decide("reject")}>Reject</button>
          </div>
          {blocked && <p className="problem">A problem below stops the publication. Reject it with a note, so the author proposes it again.</p>}
          {failure && <p className="problem" role="alert">{failure}</p>}
        </form>
      )}
      {change.edits.map((edit) => {
        const path = edit.new_path ?? edit.path;
        return (
          <section className="edit" key={edit.id}>
            <h2>
              {edit.action === "delete" ? "Delete " : edit.before === null ? "Create " : edit.new_path ? "Move " : "Edit "}
              {change.status === "published" ? <a href={edit.action === "delete" ? historyUrl(path) : pageUrl(path)}>{path}</a> : path}
              {edit.new_path && <span className="quiet"> from {edit.path}</span>}
            </h2>
            {edit.merged && <p className="notice">The page changed while this was written. The two touch different lines, so both stay. Below is what this one {change.status === "proposed" ? "would change" : "changed"}.</p>}
            {edit.problems.map((problem) => <pre className="problem" key={problem}>{problem}</pre>)}
            {edit.warnings.map((warning) => <p className="warning" key={warning}>{warning.split("`").map((piece, index) => (index % 2 ? <code key={index}>{piece}</code> : piece))}</p>)}
            <Compare kind={edit.kind} path={path} title={path} before={edit.before} after={edit.after} />
          </section>
        );
      })}
    </main>
  );
}
