import { type Kind, kindOf, nameOf } from "@lonely-wiki/core/kinds";
import { Suspense, lazy, useCallback, useEffect, useState } from "react";

import { ApiError, type DocumentEntry, type EditReport, type FullRevision, type Me, type WikiDocument, get, post, query, submit } from "./api.ts";
import { PageBody } from "./body.tsx";
import { Compare } from "./compare.tsx";
import { DiagramEdit, hasCanvas } from "./diagrams/edit.tsx";
import { StoryView } from "./diagrams/view.tsx";
import { useAction, useDebounced, useTitle } from "./hooks.ts";
import { go, pageUrl, setUnsaved } from "./router.tsx";
import { blank } from "./templates.ts";

const TextEditor = lazy(() => import("./text-editor.tsx"));

interface Opened {
  content: string;
  revision: number | null;
  may_publish: boolean;
  title: string;
}

export function EditScreen({ path, me, documents, onChanged }: { path: string; me: Me; documents: readonly DocumentEntry[]; onChanged: () => void }) {
  const [opened, setOpened] = useState<Opened | null>(null);
  const [problem, setProblem] = useState("");
  useTitle(`Edit ${nameOf(path)}`);
  const open = useCallback(() => {
    setProblem("");
    get<WikiDocument>(query("/document", { path })).then(
      (found) => {
        if (found.deleted) setOpened({ content: found.content || blank(path), revision: null, may_publish: found.may_publish, title: found.title });
        else setOpened({ content: found.content, revision: found.revision, may_publish: found.may_publish, title: found.title });
      },
      (reason: Error) => {
        if (reason instanceof ApiError && reason.status === 404) setOpened({ content: blank(path), revision: null, may_publish: me.can.publish, title: nameOf(path) });
        else setProblem(reason.message);
      },
    );
  }, [path, me.can.publish]);
  useEffect(open, [open]);
  const kind = kindOf(path);
  if (!kind) return <main className="screen"><h1>The wiki does not know this kind of file</h1><p><code>{path}</code> needs an extension such as .md, .lcl, .excalidraw, .drawio, .bpmn or .mmd.</p></main>;
  if (problem) return <main className="screen"><h1>The document could not be opened</h1><p>{problem}</p><button onClick={open}>Try again</button></main>;
  if (!opened) return <main className="screen"><p className="quiet">Opening {path}…</p></main>;
  return <Editor key={`${path}:${opened.revision}`} path={path} kind={kind} opened={opened} documents={documents} onChanged={onChanged} />;
}

function Editor({ path, kind, opened, documents, onChanged }: {
  path: string; kind: Kind; opened: Opened; documents: readonly DocumentEntry[]; onChanged: () => void;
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
  useEffect(() => {
    setUnsaved(changed);
    try {
      if (changed) localStorage.setItem(draftKey, JSON.stringify({ base, content }));
      else localStorage.removeItem(draftKey);
    } catch {
      // The storage of the browser is full. The text is still on the screen, and leaving asks.
    }
  }, [changed, content, draftKey, base]);
  useEffect(() => () => setUnsaved(false), []);
  // What refused the last attempt may be what the person just corrected.
  useEffect(clear, [clear, content]);

  const save = (publish: boolean) => run(async () => {
    const result = await submit(message.trim() || `${isNew ? "Create" : "Edit"} ${path}`,
      [{ action: "write", path, content, base_revision: base }], publish).catch(async (reason: unknown) => {
      const reports = reason instanceof ApiError && Array.isArray(reason.details) ? reason.details as EditReport[] : [];
      if (base && reports.some((one) => one.conflict)) {
        const [before, now] = await Promise.all([get<FullRevision>(`/revisions/${base}`), get<WikiDocument>(query("/document", { path }))]);
        setOther({ before: before.content, now });
      }
      throw reason;
    });
    localStorage.removeItem(draftKey);
    setUnsaved(false);
    onChanged();
    go(result.status === "proposed" || result.merged.length ? `/changes/${result.id}` : pageUrl(path));
  });
  const discard = () => {
    localStorage.removeItem(draftKey);
    setUnsaved(false);
    go(isNew ? "/recent" : pageUrl(path));
  };
  return (
    <main className="editor">
      <form className="editor-bar" onSubmit={(event) => { event.preventDefault(); void save(opened.may_publish); }}>
        <h1>{isNew ? `New: ${path}` : path}</h1>
        <input aria-label="What changed and why" placeholder="What changed and why" value={message} maxLength={2000}
          onChange={(event) => setMessage(event.target.value)} />
        {opened.may_publish && <button className="primary" disabled={busy || (!changed && !isNew)}>Publish</button>}
        <button type="button" className={opened.may_publish ? "" : "primary"} disabled={busy || (!changed && !isNew)} onClick={() => void save(false)}>Propose</button>
        <button type="button" className="quiet-button" onClick={discard}>{changed ? "Discard" : "Close"}</button>
      </form>
      {error && !other && <pre className="problem editor-problem" role="alert">{error}</pre>}
      {other && (
        <section className="conflict" aria-label="Changed meanwhile">
          <p role="alert"><strong>{other.now.author} changed this while you wrote,</strong> in the same place as you. Nothing was saved. This is what changed:</p>
          <Compare kind={kind} path={path} title={path} before={other.before} after={other.now.content} />
          <div className="actions">
            <button type="button" onClick={() => { setBase(other.now.revision); setOther(null); }}>My text has it now: let me save</button>
            <a href={pageUrl(path)} target="_blank" rel="noreferrer">Open the current version beside</a>
          </div>
        </section>
      )}
      {draft !== null && changed && <p className="notice">This is the draft you left in this browser.</p>}
      {hasCanvas(kind) ? <DiagramEdit kind={kind} content={draft ?? opened.content} onChange={setContent} />
        : kind === "image" ? <ImagePick path={path} onPick={setContent} />
          : (
            <div className="edit-sides">
              <Suspense fallback={<p className="quiet">Loading the editor…</p>}>
                <TextEditor content={draft ?? opened.content} label={`The text of ${path}`} plain={kind !== "page"} documents={documents} onChange={setContent} />
              </Suspense>
              <div className="preview" aria-label="Preview">
                {kind === "page" ? <PagePreview path={path} content={content} /> : <StoryPreview path={path} title={opened.title} content={content} />}
              </div>
            </div>
          )}
    </main>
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

function PagePreview({ path, content }: { path: string; content: string }) {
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
  }, [path, settled]);
  return error ? <p className="problem" role="alert">The preview stopped: {error}</p> : <PageBody html={html} />;
}

function StoryPreview({ path, title, content }: { path: string; title: string; content: string }) {
  return <StoryView path={path} title={title} content={useDebounced(content, 500)} />;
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
      <label>The image for {path}<input type="file" accept={extension} onChange={(event) => pick(event.target.files?.[0])} /></label>
      {shown && <img className="picture" alt="The chosen file" src={shown} />}
    </div>
  );
}
