import { KINDS, type Kind, folderOf, kindOf, nameOf } from "@lonely-wiki/core/kinds";
import { checkPath } from "@lonely-wiki/core/paths";
import { type FormEvent, Suspense, lazy, useCallback, useContext, useEffect, useRef, useState } from "react";

import { ApiError, type DocumentEntry, type EditReport, type FullRevision, type Me, type WikiDocument, get, post, query, submit } from "./api.ts";
import { PageBody } from "./body.tsx";
import { Compare } from "./compare.tsx";
import { DiagramEdit, hasCanvas } from "./diagrams/edit.tsx";
import { DiagramsInPlace, editsInPlace } from "./diagrams/in-place.ts";
import { MermaidPreview, StoryView } from "./diagrams/view.tsx";
import { useAction, useDebounced, useTitle } from "./hooks.ts";
import { Icon } from "./icons.tsx";
import { kindName } from "./kind-names.ts";
import { go, pageUrl, setUnsaved } from "./router.tsx";
import { blank } from "./templates.ts";
import { rich, t } from "./words.ts";

const TextEditor = lazy(() => import("./text-editor.tsx"));

/** What the text editor lets a button do: put a text where the cursor is. */
export interface TextHandle { insert: (text: string) => void }

/** What a save did: the change it made, whether it waits for a review, and what it was joined with. */
export interface Saved { id: number; status: string; merged: string[] }

interface Opened {
  content: string;
  revision: number | null;
  may_publish: boolean;
  title: string;
}

/** The document as it is now, or the blank one of its kind when nobody wrote it yet. */
export function useOpened(path: string, mayPublish: boolean): { opened: Opened | null; problem: string; open: () => void } {
  const [opened, setOpened] = useState<Opened | null>(null);
  const [problem, setProblem] = useState("");
  const open = useCallback(() => {
    setProblem("");
    get<WikiDocument>(query("/document", { path })).then(
      (found) => {
        if (found.deleted) setOpened({ content: found.content || blank(path), revision: null, may_publish: found.may_publish, title: found.title });
        else setOpened({ content: found.content, revision: found.revision, may_publish: found.may_publish, title: found.title });
      },
      (reason: Error) => {
        if (reason instanceof ApiError && reason.status === 404) setOpened({ content: blank(path), revision: null, may_publish: mayPublish, title: nameOf(path) });
        else setProblem(reason.message);
      },
    );
  }, [path, mayPublish]);
  useEffect(open, [open]);
  return { opened, problem, open };
}

export function EditScreen({ path, me, documents, onChanged }: { path: string; me: Me; documents: readonly DocumentEntry[]; onChanged: () => void }) {
  const { opened, problem, open } = useOpened(path, me.can.publish);
  useTitle(t("Edit {name}", { name: nameOf(path) }));
  const kind = kindOf(path);
  if (!kind) return <main className="screen"><h1>{t("The wiki does not know this kind of file")}</h1><p>{rich("{path} needs an extension such as .md, .lcl, .excalidraw, .drawio, .bpmn or .mmd.", { path: <code>{path}</code> })}</p></main>;
  if (problem) return <main className="screen"><h1>{t("The document could not be opened")}</h1><p>{problem}</p><button onClick={open}>{t("Try again")}</button></main>;
  if (!opened) return <main className="screen"><p className="quiet">{t("Opening {path}…", { path })}</p></main>;
  const isNew = opened.revision === null;
  return (
    <Editor key={`${path}:${opened.revision}`} path={path} kind={kind} opened={opened} documents={documents}
      onSaved={(result) => { onChanged(); go(result.status === "proposed" || result.merged.length ? `/changes/${result.id}` : pageUrl(path)); }}
      onClose={() => go(isNew ? "/recent" : pageUrl(path))} />
  );
}

/**
 * The editor of one document, with what saves it. On its own screen it fills the window; `within`
 * a dialog it fills the dialog, and leaves the question of leaving the screen to whoever opened it.
 */
export function Editor({ path, kind, opened, documents, within = false, onSaved, onClose }: {
  path: string; kind: Kind; opened: Opened; documents: readonly DocumentEntry[]; within?: boolean; onSaved: (saved: Saved) => void; onClose: () => void;
}) {
  const draftKey = `lonely-wiki-draft:${path}`;
  const [left] = useState(() => draftAt(draftKey));
  const draft = left?.content ?? null;
  const [content, setContent] = useState(draft ?? opened.content);
  const [message, setMessage] = useState("");
  const { busy, error, run, clear } = useAction();
  // A draft goes on from the version it was written over, so saving joins it with what came after.
  const [base, setBase] = useState(left ? left.base : opened.revision);
  const [other, setOther] = useState<{ before: string; now: WikiDocument } | null>(null);
  const isNew = opened.revision === null;
  const changed = content !== opened.content;
  const inPlace = useContext(DiagramsInPlace);
  const text = useRef<TextHandle | null>(null);
  useEffect(() => {
    if (!within) setUnsaved(changed);
    try {
      if (changed) localStorage.setItem(draftKey, JSON.stringify({ base, content }));
      else localStorage.removeItem(draftKey);
    } catch {
      // The storage of the browser is full. The text is still on the screen, and leaving asks.
    }
  }, [changed, content, draftKey, base, within]);
  useEffect(() => () => { if (!within) setUnsaved(false); }, [within]);
  // What refused the last attempt may be what the person just corrected.
  useEffect(clear, [clear, content]);

  const save = (publish: boolean) => run(async () => {
    const result = await submit(message.trim() || (isNew ? t("Create {path}", { path }) : t("Edit {path}", { path })),
      [{ action: "write", path, content, base_revision: base }], publish).catch(async (reason: unknown) => {
      const reports = reason instanceof ApiError && Array.isArray(reason.details) ? reason.details as EditReport[] : [];
      if (base && reports.some((one) => one.conflict)) {
        const [before, now] = await Promise.all([get<FullRevision>(`/revisions/${base}`), get<WikiDocument>(query("/document", { path }))]);
        setOther({ before: before.content, now });
      }
      throw reason;
    });
    localStorage.removeItem(draftKey);
    if (!within) setUnsaved(false);
    onSaved(result);
  });
  const discard = () => {
    localStorage.removeItem(draftKey);
    if (!within) setUnsaved(false);
    onClose();
  };
  const Root = within ? "div" : "main";
  const root = useRef<HTMLElement>(null);
  // In a dialog the keys go to the editor at once, unless its text already took them.
  useEffect(() => {
    if (within && !root.current?.contains(document.activeElement)) root.current?.focus();
  }, [within]);
  // In a dialog, Escape closes it when nothing would be lost and the key was not for the drawing.
  const escape = (event: React.KeyboardEvent) => {
    if (event.key === "Escape" && !changed && !(event.target as Element).closest(".edit-sides, .edit-split, .edit-canvas")) onClose();
  };
  return (
    <Root className="editor" ref={root as React.Ref<HTMLDivElement>} tabIndex={within ? -1 : undefined} onKeyDown={within ? escape : undefined}>
      <form className="editor-bar" onSubmit={(event) => { event.preventDefault(); void save(opened.may_publish); }}>
        <h1>{isNew ? t("New: {path}", { path }) : path}</h1>
        <input aria-label={t("What changed and why")} placeholder={t("What changed and why")} value={message} maxLength={2000}
          onChange={(event) => setMessage(event.target.value)} />
        {opened.may_publish && <button className="primary" disabled={busy || (!changed && !isNew)}>{t("Publish")}</button>}
        <button type="button" className={opened.may_publish ? "" : "primary"} disabled={busy || (!changed && !isNew)} onClick={() => void save(false)}>{t("Propose")}</button>
        <button type="button" className="quiet-button" onClick={discard}>{changed ? t("Discard") : t("Close")}</button>
      </form>
      {error && !other && <pre className="problem editor-problem" role="alert">{error}</pre>}
      {other && (
        <section className="conflict" aria-label={t("Changed meanwhile")}>
          <p role="alert">{rich("<strong>{author} changed this while you wrote,</strong> in the same place as you. Nothing was saved. This is what changed:", { author: other.now.author, strong: (words) => <strong>{words}</strong> })}</p>
          <Compare kind={kind} path={path} title={path} before={other.before} after={other.now.content} />
          <div className="actions">
            <button type="button" onClick={() => { setBase(other.now.revision); setOther(null); }}>{t("My text has it now: let me save")}</button>
            <a href={pageUrl(path)} target="_blank" rel="noreferrer">{t("Open the current version beside")}</a>
          </div>
        </section>
      )}
      {draft !== null && changed && <p className="notice">{t("This is the draft you left in this browser.")}</p>}
      {kind === "page" && inPlace && !within && <InsertDiagram page={path} documents={documents} onDrawn={(drawn) => text.current?.insert(`![[${drawn}]]`)} />}
      {hasCanvas(kind) ? <DiagramEdit kind={kind} content={draft ?? opened.content} onChange={setContent} />
        : kind === "image" ? <ImagePick path={path} onPick={setContent} />
          : (
            <div className="edit-sides">
              <Suspense fallback={<p className="quiet">{t("Loading the editor…")}</p>}>
                <TextEditor content={draft ?? opened.content} label={t("The text of {path}", { path })} plain={kind !== "page"} documents={documents} handle={text} onChange={setContent} />
              </Suspense>
              <div className="preview" aria-label={t("Preview")}>
                {kind === "page" ? <PagePreview path={path} content={content} turn={inPlace?.turn ?? 0} /> : <TextPreview kind={kind} path={path} title={opened.title} content={content} />}
              </div>
            </div>
          )}
    </Root>
  );
}

const DRAWN = KINDS.filter((info) => editsInPlace(info.kind));

/** Draw a new diagram without leaving the page: it is saved beside the page, and the page gets its embed. */
function InsertDiagram({ page, documents, onDrawn }: { page: string; documents: readonly DocumentEntry[]; onDrawn: (path: string) => void }) {
  const inPlace = useContext(DiagramsInPlace);
  const [open, setOpen] = useState(false);
  const [kind, setKind] = useState<Kind>("lonely-chart");
  const [name, setName] = useState("");
  const [problem, setProblem] = useState("");
  const folder = folderOf(page);
  const draw = (event: FormEvent) => {
    event.preventDefault();
    const extension = DRAWN.find((info) => info.kind === kind)?.extensions[0] ?? "";
    const checked = checkPath(`${folder ? `${folder}/` : ""}${name.trim()}${extension}`);
    if ("problem" in checked) return setProblem(checked.problem);
    if (documents.some((one) => one.path.toLowerCase() === checked.path.toLowerCase())) return setProblem(t("`{path}` exists already. Choose another name, or embed it with ![[{path}]].", { path: checked.path }));
    setProblem("");
    inPlace?.open({ path: checked.path, onSaved: () => { onDrawn(checked.path); setOpen(false); setName(""); } });
  };
  return (
    <div className="editor-tools">
      {!open ? <button type="button" onClick={() => setOpen(true)}><Icon name="plus" />{t("Insert a diagram")}</button> : (
        <form onSubmit={draw}>
          <label>{t("Kind")} <select value={kind} onChange={(event) => setKind(event.target.value as Kind)}>{DRAWN.map((info) => <option key={info.kind} value={info.kind}>{kindName(info.kind)}</option>)}</select></label>
          <label>{t("Name")} <input value={name} onChange={(event) => { setName(event.target.value); setProblem(""); }} required autoFocus spellCheck={false} placeholder={t("How a payment is authorized")} /></label>
          <button className="primary">{t("Draw it")}</button>
          <button type="button" className="quiet-button" onClick={() => { setOpen(false); setProblem(""); }}>{t("Cancel")}</button>
          <span className="quiet">{folder
            ? rich("Saved in {folder}, and embedded where the cursor is, or at the end of the page.", { folder: <code>{folder}/</code> })
            : t("Saved in the top folder, and embedded where the cursor is, or at the end of the page.")}</span>
        </form>
      )}
      {problem && <p className="problem" role="alert">{problem}</p>}
    </div>
  );
}

function draftAt(key: string): { base: number | null; content: string } | null {
  try {
    const found = JSON.parse(localStorage.getItem(key) ?? "null") as { base: number | null; content: string } | null;
    return typeof found?.content === "string" ? found : null;
  } catch {
    return null;
  }
}

function PagePreview({ path, content, turn }: { path: string; content: string; turn: number }) {
  const settled = useDebounced(content, 300);
  const [html, setHtml] = useState("");
  const [error, setError] = useState("");
  useEffect(() => {
    let current = true;
    post<{ html: string }>("/preview", { path, content: settled }).then(
      (answer) => { if (current) { setHtml(answer.html); setError(""); } },
      (reason: Error) => current && setError(reason.message),
    );
    return () => { current = false; };
    // A diagram of the page was saved in its editor, so the page draws it again.
  }, [path, settled, turn]);
  return error ? <p className="problem" role="alert">{t("The preview stopped: {error}", { error })}</p> : <PageBody html={html} />;
}

/** A story is built by the server, so it waits longer for the typing to stop than a diagram drawn here. */
function TextPreview({ kind, path, title, content }: { kind: Kind; path: string; title: string; content: string }) {
  const settled = useDebounced(content, kind === "mermaid" ? 200 : 500);
  return kind === "mermaid" ? <MermaidPreview title={title} content={settled} /> : <StoryView path={path} title={title} content={settled} />;
}

function ImagePick({ path, onPick }: { path: string; onPick: (base64: string) => void }) {
  const [shown, setShown] = useState("");
  const pick = (file: File | undefined) => {
    if (!file) return;
    const reader = new FileReader();
    reader.onload = () => {
      const url = String(reader.result);
      setShown(url);
      onPick(url.slice(url.indexOf(",") + 1));
    };
    reader.readAsDataURL(file);
  };
  const extension = path.slice(path.lastIndexOf("."));
  return (
    <div className="screen">
      <label>{t("The image for {path}", { path })}<input type="file" accept={extension} onChange={(event) => pick(event.target.files?.[0])} /></label>
      {shown && <img className="picture" alt={t("The chosen file")} src={shown} />}
    </div>
  );
}
