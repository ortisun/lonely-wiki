// The form that asks where the document of a diagram goes, when a diagram written in a page
// becomes a document of its own. It refuses a path before anything is written: one that is not
// a path of the wiki, one of another kind, one that a document or a waiting document has, and
// what the wiki itself refuses, such as a folder that is closed to the person. The rule of the
// text is in `make-document.ts`.
import { type Kind, nameOf } from "@lonely-wiki/core/kinds";
import { type FormEvent, useEffect, useId, useRef, useState } from "react";

import { type DocumentEntry, type EditReport, post } from "../api.ts";
import { useAction } from "../hooks.ts";
import { Field, Form } from "../validation.tsx";
import { t } from "../words.ts";
import { type PlaceProblem, checkPlace, placeFor } from "./make-document.ts";
import { Dialog } from "./shell.tsx";

/** The name that the document of a diagram of a page gets until the person writes another. */
function nameFor(kind: Kind, page: string): string {
  switch (kind) {
    case "lonely-chart": return t("{page} story", { page });
    case "excalidraw": return t("{page} drawing", { page });
    case "bpmn": return t("{page} process", { page });
    default: return t("{page} diagram", { page });
  }
}

/** What is wrong with a path, as the form says it. What the rule of the paths says is said as it is. */
function said(problem: PlaceProblem): string {
  if (problem.why === "path") return problem.said;
  if (problem.why === "kind") return t("`{path}` has the extension of another kind. The document of this diagram ends in {extension}.", { path: problem.path, extension: problem.extension });
  if (problem.why === "waits") return t("`{path}` already waits to be saved with this page. Choose another path.", { path: problem.path });
  return t("`{path}` exists already. Choose another path.", { path: problem.path });
}

/**
 * Asks for the path of the document that a diagram becomes, and calls `onMade` with it once
 * nothing refuses it. Over a page it is a dialog of its own, which takes the focus and gives
 * it back. Inside another dialog it stands where it is put.
 */
export function DocumentPlace({ kind, page, content, documents, waiting, over = false, onMade, onClose }: {
  kind: Kind;
  /** The page that holds the diagram: the document goes in its folder unless the person says otherwise. */
  page: string;
  /** The diagram. The wiki checks it as a document of its kind before anything is written. */
  content: string;
  documents: readonly DocumentEntry[];
  /** The paths of what already waits to be saved with the page. */
  waiting: readonly string[];
  /** Whether the form opens over the page, in a dialog of its own. */
  over?: boolean;
  /** Make the document at this path. Answers what is wrong when the diagram cannot go there after all. */
  onMade: (path: string) => string | undefined;
  onClose: () => void;
}) {
  const exists = (path: string): boolean => documents.some((one) => one.path.toLowerCase() === path.toLowerCase());
  const waits = (path: string): boolean => waiting.some((one) => one.toLowerCase() === path.toLowerCase());
  const [path, setPath] = useState(() => placeFor(page, kind, nameFor(kind, nameOf(page)), (one) => exists(one) || waits(one)));
  const { busy, error, run, clear } = useAction();
  const field = useRef<HTMLInputElement>(null);
  const [title, hint, problem] = [useId(), useId(), useId()];
  // The keys go to the path at once, with the name selected: it is what most people change.
  useEffect(() => {
    field.current?.focus();
    const name = field.current?.value.lastIndexOf("/") ?? -1;
    const dot = field.current?.value.lastIndexOf(".") ?? -1;
    if (dot > name + 1) field.current?.setSelectionRange(name + 1, dot);
  }, []);
  const make = (event: FormEvent) => {
    event.preventDefault();
    event.stopPropagation();
    void run(async () => {
      const checked = checkPlace(path, kind, { exists, waits });
      if ("problem" in checked) throw new Error(said(checked.problem));
      // The wiki knows what this browser does not: a folder that is closed, a document that someone just wrote.
      const [report] = await post<EditReport[]>("/check", { edits: [{ action: "write", path: checked.path, content, base_revision: null }] });
      if (report && report.does !== "create") throw new Error(said({ why: "exists", path: checked.path }));
      if (report?.problems.length) throw new Error(t("The wiki does not take this diagram as a document. {problems}", { problems: report.problems.join(" ") }));
      const refused = onMade(checked.path);
      if (refused) throw new Error(refused);
    }).then(() => field.current?.focus());
  };
  const form = (
    <Form className="document-place" aria-labelledby={title} onSubmit={make}
      onKeyDown={(event) => { if (event.key === "Escape") { event.stopPropagation(); onClose(); } }}>
      <h2 id={title}>{t("Make it a document")}</h2>
      <p id={hint} className="quiet">{t("The diagram leaves the text of this page and becomes a document of its own, with its name and its versions, which this page embeds and other pages can show. It is saved with the page, in the same change.")}</p>
      <label>{t("Path of the document")}
        <Field ref={field} value={path} required spellCheck={false} autoComplete="off" aria-describedby={`${hint}${error ? ` ${problem}` : ""}`} aria-invalid={error ? true : undefined}
          onChange={(event) => { setPath(event.target.value); clear(); }} />
      </label>
      {error && <p id={problem} className="problem" role="alert">{error}</p>}
      <div className="actions">
        <button className="primary" disabled={busy}>{t("Make it a document")}</button>
        <button type="button" className="quiet-button" onClick={onClose}>{t("Cancel")}</button>
        {busy && <span className="quiet" role="status">{t("Checking the path…")}</span>}
      </div>
    </Form>
  );
  return over ? <Dialog small label={t("Make a document of a diagram of {name}", { name: nameOf(page) })}>{form}</Dialog> : form;
}
