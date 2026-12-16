// Documents in and out as files. The path of a document is the path of its file, so a folder of
// Markdown and diagrams, such as a vault of Obsidian, comes in as it is.
import { kindOf } from "@lonely-wiki/core/kinds";
import { checkPath } from "@lonely-wiki/core/paths";
import { useRef, useState } from "react";

import { type DocumentEntry, type Edit, type EditReport, type Me, post, submit } from "./api.ts";
import { useAction, useTitle } from "./hooks.ts";
import { go, pageUrl } from "./router.tsx";

/** What one change holds at most, in edits and in characters, under the limits of the server. */
const MOST_EDITS = 100;
const MOST_SIZE = 16 * 1024 * 1024;

interface Plan {
  folder: string;
  batches: Edit[][];
  reports: EditReport[];
  ignored: string[];
}

export function FilesScreen({ me, documents, onChanged }: { me: Me; documents: readonly DocumentEntry[]; onChanged: () => void }) {
  const input = useRef<HTMLInputElement>(null);
  const [under, setUnder] = useState("");
  const [plan, setPlan] = useState<Plan | null>(null);
  const [progress, setProgress] = useState("");
  const { busy, error, run } = useAction();
  useTitle("Import and export");

  const read = (files: File[]) => run(async () => {
    setPlan(null);
    if (!files.length) return;
    const folder = files[0]?.webkitRelativePath.split("/")[0] ?? "";
    const prefix = under.trim().replace(/^\/+|\/+$/g, "");
    const current = new Map(documents.map((one) => [one.path.toLowerCase(), one]));
    const edits: Edit[] = [];
    const ignored: string[] = [];
    for (const [index, file] of files.entries()) {
      setProgress(`Reading ${index + 1} of ${files.length}`);
      const inside = file.webkitRelativePath.split("/").slice(1).join("/");
      // A part that starts with a dot is the business of another tool, such as .git or .obsidian.
      if (inside.split("/").some((part) => part.startsWith("."))) continue;
      const checked = checkPath(prefix ? `${prefix}/${inside}` : inside);
      if ("problem" in checked) { ignored.push(`${inside}: ${kindOf(inside) ? checked.problem : "not a kind the wiki keeps"}`); continue; }
      const known = current.get(checked.path.toLowerCase());
      edits.push({
        action: "write", path: known?.path ?? checked.path, content: kindOf(checked.path) === "image" ? await base64(file) : await file.text(),
        base_revision: known?.current_revision_id ?? null,
      });
    }
    const batches = inBatches(edits);
    const reports: EditReport[] = [];
    for (const batch of batches) {
      setProgress(`Checking ${reports.length + batch.length} of ${edits.length}`);
      reports.push(...await post<EditReport[]>("/check", { edits: batch }));
    }
    setProgress("");
    setPlan({ folder, batches, reports, ignored });
  });

  const bring = (found: Plan, publish: boolean) => run(async () => {
    const good = new Set(found.reports.filter((one) => !one.problems.length && one.does !== "nothing").map((one) => one.path));
    const batches = found.batches.map((batch) => batch.filter((edit) => good.has(edit.path))).filter((batch) => batch.length);
    let last = { id: 0, status: "" };
    for (const [index, batch] of batches.entries()) {
      setProgress(`Saving part ${index + 1} of ${batches.length}`);
      last = await submit(`Import ${found.folder}${batches.length > 1 ? `, part ${index + 1} of ${batches.length}` : ""}`, batch, publish);
      onChanged();
    }
    setProgress("");
    go(batches.length === 1 ? `/changes/${last.id}` : publish ? "/recent" : "/review");
  });

  const count = (does: EditReport["does"]) => plan?.reports.filter((one) => one.does === does && !one.problems.length).length ?? 0;
  const refused = plan?.reports.filter((one) => one.problems.length) ?? [];
  const ready = count("create") + count("edit");
  return (
    <main className="screen">
      <h1>Import and export</h1>
      <h2>Export</h2>
      <p>One zip with every document at its path, as a file that its own tool opens: Markdown, LCL, Excalidraw, draw.io, BPMN and images. It holds the current versions, without the history.</p>
      <p><a className="button" href="/api/export" download>Download the wiki</a></p>
      {me.can.propose && <>
        <h2>Import</h2>
        <p>Choose a folder of files, such as a vault of Obsidian. You see what would change before anything is saved. Nothing is deleted.</p>
        <form className="panel stack" onSubmit={(event) => { event.preventDefault(); input.current?.click(); }}>
          <label>Put it under this folder of the wiki<input value={under} onChange={(event) => setUnder(event.target.value)} placeholder="Leave empty for the top" spellCheck={false} /></label>
          <input ref={input} type="file" hidden multiple {...{ webkitdirectory: "" }} aria-label="Folder to import"
            onChange={(event) => { void read([...(event.target.files ?? [])]); event.target.value = ""; }} />
          <div className="actions"><button className={plan ? "" : "primary"} disabled={busy}>Choose a folder…</button></div>
          {progress && <p className="quiet" role="status">{progress}…</p>}
          {error && <pre className="problem" role="alert">{error}</pre>}
        </form>
        {plan && (
          <section aria-label="What the import does">
            <h3>{plan.folder}</h3>
            <p>{count("create")} new, {count("edit")} changed, {count("nothing")} the same{refused.length > 0 && `, ${refused.length} refused`}{plan.ignored.length > 0 && `, ${plan.ignored.length} ignored`}.</p>
            {ready > 0 ? (
              <div className="actions">
                {me.can.publish && <button className="primary" disabled={busy} onClick={() => void bring(plan, true)}>Publish {ready} {ready === 1 ? "document" : "documents"}</button>}
                <button className={me.can.publish ? "" : "primary"} disabled={busy} onClick={() => void bring(plan, false)}>Propose</button>
              </div>
            ) : <p className="quiet">There is nothing to bring.</p>}
            {refused.length > 0 && <><h3>Refused</h3><ul className="results">{refused.map((one) => <li key={one.path}><code>{one.path}</code><pre className="problem">{one.problems.join("\n")}</pre></li>)}</ul></>}
            {plan.ignored.length > 0 && <details><summary>Ignored</summary><ul>{plan.ignored.map((one) => <li key={one}>{one}</li>)}</ul></details>}
            <details open={plan.reports.length <= 20}><summary>Every document</summary>
              <ul className="results">{plan.reports.filter((one) => !one.problems.length).map((one) => <li key={one.path}>{one.does === "create" ? one.path : <a href={pageUrl(one.path)}>{one.path}</a>} <span className="quiet">{DOES[one.does]}</span></li>)}</ul>
            </details>
          </section>
        )}
      </>}
    </main>
  );
}

const DOES = { create: "new", edit: "changed", move: "moved", delete: "deleted", nothing: "the same" } as const;

function inBatches(edits: readonly Edit[]): Edit[][] {
  const batches: Edit[][] = [];
  let size = 0;
  for (const edit of edits) {
    const length = edit.content?.length ?? 0;
    const last = batches.at(-1);
    if (!last || last.length >= MOST_EDITS || size + length > MOST_SIZE) { batches.push([edit]); size = length; }
    else { last.push(edit); size += length; }
  }
  return batches;
}

function base64(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result).split(",")[1] ?? "");
    reader.onerror = () => reject(reader.error ?? new Error(`${file.name} cannot be read.`));
    reader.readAsDataURL(file);
  });
}
