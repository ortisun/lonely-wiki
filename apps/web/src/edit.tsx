import { IMAGE_TYPES, KINDS, type Kind, MAX_BYTES, extensionOf, folderOf, isBytes, kindOf, nameOf } from "@lonely-wiki/core/kinds";
import { checkPath } from "@lonely-wiki/core/paths";
import { type FormEvent, Suspense, lazy, useCallback, useContext, useEffect, useRef, useState } from "react";

import { ApiError, type DocumentEntry, type EditReport, type FullRevision, type Me, type WikiDocument, get, post, query, submit } from "./api.ts";
import { PageBody, type Pending } from "./body.tsx";
import { base64 } from "./bytes.ts";
import { Compare } from "./compare.tsx";
import { BlockDraw } from "./diagrams/block-edit.tsx";
import { DrawioAddress } from "./diagrams/drawio.tsx";
import { DiagramEdit, hasCanvas } from "./diagrams/edit.tsx";
import { DiagramsInPlace, editsInPlace } from "./diagrams/in-place.ts";
import { FileCard, TextPreview, fileSize } from "./diagrams/view.tsx";
import { useAction, useDebounced, useTitle } from "./hooks.ts";
import { Icon } from "./icons.tsx";
import { kindName } from "./kind-names.ts";
import { go, pageUrl, setUnsaved } from "./router.tsx";
import { Suggestions, useFound } from "./suggestions.tsx";
import { blank, fill, isTemplate } from "./templates.ts";
import { TogetherLine } from "./together-line.tsx";
import { others, useTogether } from "./together-state.ts";
import { type Drew, blocksOf, holdDiagram, putDiagram } from "./visual/diagrams.ts";
import { useFigures } from "./visual/figures.ts";
import { type PageHandle, watched } from "./visual/handle.ts";
import { ModeSwitch, useEditorMode } from "./visual/mode.tsx";
import { rich, t } from "./words.ts";

const TextEditor = lazy(() => import("./text-editor.tsx"));
const FormatBar = lazy(() => import("./visual/toolbar.tsx"));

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

/**
 * The document as it is now. When nobody wrote it yet, the blank one of its kind, or the content
 * of the template that `from` names, with the name of the new document, today and its author.
 */
export function useOpened(path: string, mayPublish: boolean, from?: { template: string; author: string }): { opened: Opened | null; problem: string; open: () => void } {
  const [opened, setOpened] = useState<Opened | null>(null);
  const [problem, setProblem] = useState("");
  const template = from && isTemplate(from.template) && kindOf(from.template) === kindOf(path) ? from.template : "";
  const author = from?.author ?? "";
  const open = useCallback(() => {
    setProblem("");
    const start = (): Promise<string> => (template
      ? get<WikiDocument>(query("/document", { path: template })).then((found) => fill(found.content, path, { author }),
        (reason: Error) => { throw new Error(t("The template {template} could not be read. {reason}", { template, reason: reason.message })); })
      : Promise.resolve(blank(path)));
    get<WikiDocument>(query("/document", { path })).then(
      (found) => {
        if (found.deleted) setOpened({ content: found.content || blank(path), revision: null, may_publish: found.may_publish, title: found.title });
        else setOpened({ content: found.content, revision: found.revision, may_publish: found.may_publish, title: found.title });
      },
      (reason: Error) => {
        if (reason instanceof ApiError && reason.status === 404) {
          start().then((content) => setOpened({ content, revision: null, may_publish: mayPublish, title: nameOf(path) }), (failed: Error) => setProblem(failed.message));
        } else setProblem(reason.message);
      },
    );
  }, [path, mayPublish, template, author]);
  useEffect(open, [open]);
  return { opened, problem, open };
}

export function EditScreen({ path, from, me, documents, onChanged }: { path: string; from?: string | null; me: Me; documents: readonly DocumentEntry[]; onChanged: () => void }) {
  const { opened, problem, open } = useOpened(path, me.can.publish, from ? { template: from, author: me.name } : undefined);
  useTitle(t("Edit {name}", { name: nameOf(path) }));
  const kind = kindOf(path);
  if (!kind) return <main className="screen"><h1>{t("The wiki does not know this kind of file")}</h1><p>{rich("{path} needs an extension such as .md, .lcl, .excalidraw, .drawio, .bpmn or .mmd.", { path: <code>{path}</code> })}</p></main>;
  if (problem) return <main className="screen"><h1>{t("The document could not be opened")}</h1><p>{problem}</p><button onClick={open}>{t("Try again")}</button></main>;
  if (!opened) return <main className="screen"><p className="quiet">{t("Opening {path}…", { path })}</p></main>;
  const isNew = opened.revision === null;
  return (
    <Editor key={`${path}:${opened.revision}`} path={path} kind={kind} opened={opened} documents={documents} papers={me.sources}
      onSaved={(result) => { onChanged(); go(result.status === "proposed" || result.merged.length ? `/changes/${result.id}` : pageUrl(path)); }}
      onClose={() => go(isNew ? "/recent" : pageUrl(path))} />
  );
}

/**
 * The editor of one document, with what saves it. On its own screen it fills the window; `within`
 * a dialog it fills the dialog, and leaves the question of leaving the screen to whoever opened it.
 */
export function Editor({ path, kind, opened, documents, within = false, papers = false, onSaved, onClose }: {
  path: string; kind: Kind; opened: Opened; documents: readonly DocumentEntry[]; within?: boolean; onSaved: (saved: Saved) => void; onClose: () => void;
  /** Whether the suggestions of a page offer papers to cite. */
  papers?: boolean;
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
  // A text that exists is written with whoever else has it open: a page, a Mermaid diagram, a story.
  const shared = useTogether(path, !isNew && !hasCanvas(kind) && !isBytes(kind));
  // The session that the editor is bound to. Without one, the person writes alone, as always.
  const session = shared.stage === "alone" ? null : shared.session;
  const joined = shared.stage === "together";
  // The version that the text goes on from, which moves when someone of the session publishes.
  const [published, setPublished] = useState({ revision: opened.revision, content: opened.content });
  useEffect(() => {
    if (shared.base === null || shared.base === published.revision) return undefined;
    let late = false;
    get<FullRevision>(`/revisions/${shared.base}`).then((revision) => { if (!late) setPublished({ revision: revision.id, content: revision.content }); }, () => undefined);
    return () => { late = true; };
  }, [shared.base, published.revision]);
  // The version that the person said the text already has, after reading what changed outside.
  const [over, setOver] = useState<number | null>(null);
  const from = over ?? (session ? shared.base : base);
  // A draft that other people wrote over meanwhile is not in the text. It is kept until the person lets it go.
  const keptKey = `${draftKey}:kept`;
  const [kept, setKept] = useState<string | null>(() => localStorage.getItem(keptKey));
  const [copied, setCopied] = useState(false);
  // Whether the text on the screen is the draft that this browser kept.
  const [resumed, setResumed] = useState(false);
  const entered = useRef(false);
  useEffect(() => {
    if (!shared.session || shared.stage !== "together" || entered.current) return;
    entered.current = true;
    const now = shared.session.text.toString();
    setContent(now);
    if (draft === null) return;
    // Nobody wrote since the version that the draft was written over, so the draft goes on.
    if (draft === now) setResumed(true);
    else if (left?.base === shared.seed && shared.seed === opened.revision && now === opened.content) {
      shared.session.put(draft);
      setContent(draft);
      setResumed(true);
    } else {
      localStorage.setItem(keptKey, draft);
      setKept(draft);
    }
  }, [shared.session, shared.stage]);
  const changed = content !== published.content;
  // With others in the text, the text is with them, and a copy kept here would be one more version of it.
  const accompanied = joined && others(shared).length > 0;
  const inPlace = useContext(DiagramsInPlace);
  const [text] = useState(() => watched<PageHandle>());
  // The files put in a page while it is written. They are saved with the page, in the same
  // change, so a proposal carries the page and its files together.
  const [attached, setAttached] = useState<Pending>({});
  const [refusedFile, setRefusedFile] = useState("");
  const mode = useEditorMode();
  // What the text shows by itself is counted on the button even while the suggestions are closed.
  const found = useFound(path, content, documents, kind === "page");
  const figures = useFigures(path, documents, attached);
  // The diagram that is drawn over the page: a new one, or the one of a block of the text.
  const [drawing, setDrawing] = useState<Drew | null>(null);
  /** Open the editor of the diagram whose block starts at this place of the text, which is followed while others write. */
  const editDiagram = (from: number) => {
    const view = text.current?.view;
    const block = view && blocksOf(view.state).find((one) => one.start === from);
    if (!view || !block) return;
    holdDiagram(view, block.start);
    setDrawing({ kind: block.kind, content: block.content, was: block.content });
  };
  // When the editor of the diagram closes, the keys go back to the text of the page.
  const drew = useRef(false);
  useEffect(() => {
    if (!drawing && drew.current) text.current?.view.focus();
    drew.current = drawing !== null;
  }, [drawing, text]);
  const attach = async (files: readonly File[]) => {
    setRefusedFile("");
    const taken = new Set([...documents.map((one) => one.path.toLowerCase()), ...Object.keys(attached).map((one) => one.toLowerCase())]);
    for (const file of files) {
      const place = placeOf(file, path, taken);
      if ("problem" in place) { setRefusedFile(place.problem); continue; }
      taken.add(place.path.toLowerCase());
      const bytes = await base64(file).catch((reason: Error) => { setRefusedFile(reason.message); return null; });
      if (bytes === null) continue;
      setAttached((before) => ({ ...before, [place.path]: bytes }));
      text.current?.insert(`![[${place.path}]]`);
    }
  };
  useEffect(() => {
    if (!within) setUnsaved(changed);
    try {
      if (changed && !accompanied) localStorage.setItem(draftKey, JSON.stringify({ base: from, content }));
      else localStorage.removeItem(draftKey);
    } catch {
      // The storage of the browser is full. The text is still on the screen, and leaving asks.
    }
  }, [changed, content, draftKey, from, within, accompanied]);
  useEffect(() => () => { if (!within) setUnsaved(false); }, [within]);
  // What refused the last attempt may be what the person just corrected.
  useEffect(clear, [clear, content]);

  const save = (publish: boolean) => run(async () => {
    const words = message.trim() || (isNew ? t("Create {path}", { path }) : t("Edit {path}", { path }));
    // A file whose embed was erased from the text is not saved: nothing would show it.
    const files = Object.entries(attached).filter(([file]) => content.toLowerCase().includes(`[[${file.toLowerCase()}`))
      .map(([file, bytes]) => ({ action: "write" as const, path: file, content: bytes, base_revision: null }));
    // In a session the wiki saves the text that it has, which is the one everyone sees, once it got the last words written here.
    const result = await (joined && shared.session
      ? post<Saved>("/together/save", { path, message: words, publish, vector: shared.session.vector(), edits: files, ...(over === null ? {} : { base: over }) })
      : submit(words, [{ action: "write", path, content, base_revision: from }, ...files], publish)).catch(async (reason: unknown) => {
      const reports = reason instanceof ApiError && Array.isArray(reason.details) ? reason.details as EditReport[] : [];
      if (from && reports.some((one) => one.conflict)) {
        const [before, now] = await Promise.all([get<FullRevision>(`/revisions/${from}`), get<WikiDocument>(query("/document", { path }))]);
        setOther({ before: before.content, now });
      }
      throw reason;
    });
    localStorage.removeItem(draftKey);
    if (!within) setUnsaved(false);
    onSaved(result);
  });
  // While the connection of a session is down, a save would not carry what the others wrote.
  const waits = shared.stage === "away";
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
        {kind === "page" && <ModeSwitch mode={mode} found={found.links.length + found.places.length} />}
        <input aria-label={t("What changed and why")} placeholder={t("What changed and why")} value={message} maxLength={2000}
          onChange={(event) => setMessage(event.target.value)} />
        {opened.may_publish && <button className="primary" disabled={busy || waits || (!changed && !isNew)}>{t("Publish")}</button>}
        <button type="button" className={opened.may_publish ? "" : "primary"} disabled={busy || waits || (!changed && !isNew)} onClick={() => void save(false)}>{t("Propose")}</button>
        {/* With others in the text, closing the editor discards nothing: the text stays with them. */}
        <button type="button" className="quiet-button" onClick={discard}>{!changed ? t("Close") : accompanied ? t("Leave|the editor") : t("Discard")}</button>
      </form>
      <TogetherLine shared={shared} />
      {error && !other && <pre className="problem editor-problem" role="alert">{error}</pre>}
      {other && (
        <section className="conflict" aria-label={t("Changed meanwhile")}>
          <p role="alert">{rich("<strong>{author} changed this while you wrote,</strong> in the same place as you. Nothing was saved. This is what changed:", { author: other.now.author, strong: (words) => <strong>{words}</strong> })}</p>
          <Compare kind={kind} path={path} title={path} before={other.before} after={other.now.content} />
          <div className="actions">
            <button type="button" onClick={() => { setBase(other.now.revision); setOver(other.now.revision); setOther(null); }}>{t("My text has it now: let me save")}</button>
            <a href={pageUrl(path)} target="_blank" rel="noreferrer">{t("Open the current version beside")}</a>
          </div>
        </section>
      )}
      {(session ? resumed : draft !== null) && changed && kept === null && <p className="notice">{t("This is the draft you left in this browser.")}</p>}
      {kept !== null && (
        <p className="notice">{t("Other people wrote in this text after you left a draft in this browser, so the draft is not in it.")}
          <button type="button" onClick={() => void navigator.clipboard.writeText(kept).then(() => setCopied(true), () => undefined)}>{copied ? t("Copied") : t("Copy my draft")}</button>
          <button type="button" className="quiet-button" onClick={() => { localStorage.removeItem(keptKey); setKept(null); }}>{t("Forget it")}</button></p>
      )}
      {kind === "page" && !within && (
        <div className="editor-tools">
          {inPlace && <InsertDiagram page={path} documents={documents} onDrawn={(drawn) => text.current?.insert(`![[${drawn}]]`)}
            onDraw={(drawn) => setDrawing({ kind: drawn, content: blank(`${nameOf(path)}${KINDS.find((info) => info.kind === drawn)?.extensions[0] ?? ""}`), was: null })} />}
          <label className="button attach">
            <Icon name="attach" />{t("Attach a file")}
            <input type="file" multiple accept={ATTACHABLE} onChange={(event) => { void attach([...(event.target.files ?? [])]); event.target.value = ""; }} />
          </label>
          <span className="quiet attach-hint">{t("Or paste an image, or drop a file, in the text.")}</span>
        </div>
      )}
      {kind === "page" && <Suspense fallback={null}><FormatBar text={text} documents={documents} /></Suspense>}
      {refusedFile && <p className="problem editor-problem" role="alert">{refusedFile}</p>}
      {hasCanvas(kind) ? <DiagramEdit kind={kind} content={draft ?? opened.content} onChange={setContent} />
        : isBytes(kind) ? <FilePick path={path} kind={kind} onPick={setContent} />
          : (
            <div className="edit-sides">
              <Suspense fallback={<p className="quiet">{t("Loading the editor…")}</p>}>
                {/* The text of a session arrives first, so that the editor opens with what the others wrote. */}
                {shared.stage === "opening" ? <p className="quiet">{t("Loading the editor…")}</p> : (
                  <TextEditor key={session ? "together" : "alone"} content={draft ?? opened.content} label={t("The text of {path}", { path })} plain={kind !== "page"} documents={documents} handle={text}
                    visual={kind === "page" && mode.visual} figures={figures} page={path} onDiagram={kind === "page" ? editDiagram : undefined}
                    together={session?.binding} onChange={setContent} onFiles={kind === "page" ? (files) => void attach(files) : undefined} />
                )}
              </Suspense>
              {(kind !== "page" || mode.preview) && <div className="preview" aria-label={t("Preview")}>
                {kind === "page" ? <PagePreview path={path} content={content} turn={inPlace?.turn ?? 0} pending={attached} /> : <TextPreview kind={kind} path={path} title={opened.title} content={content} />}
              </div>}
              {kind === "page" && mode.suggestions && <Suggestions path={path} content={found.settled} links={found.links} places={found.places} documents={documents} text={text} sources={papers} />}
            </div>
          )}
      {drawing && (
        <BlockDraw kind={drawing.kind} page={path} content={drawing.content} existing={drawing.was !== null} documents={documents}
          onClose={() => { if (text.current) holdDiagram(text.current.view, null); setDrawing(null); }}
          onDone={(drawn, how) => {
            const view = text.current?.view;
            if (view && putDiagram(view, { ...drawing, content: drawn }, how) === "changed") return "changed";
            setDrawing(null);
            return "done";
          }} />
      )}
    </Root>
  );
}

const DRAWN = KINDS.filter((info) => editsInPlace(info.kind));

/**
 * Draw a new diagram without leaving the page. It lives in the page, written in its text and
 * published with it, or it is a document of its own, saved beside the page and embedded in it:
 * the form for a diagram that several pages show, or that needs versions of its own.
 */
function InsertDiagram({ page, documents, onDrawn, onDraw }: {
  page: string; documents: readonly DocumentEntry[];
  /** A document was saved at this path: the page gets its embed. */
  onDrawn: (path: string) => void;
  /** Draw a diagram of this kind in the page itself. */
  onDraw: (kind: Kind) => void;
}) {
  const inPlace = useContext(DiagramsInPlace);
  const drawio = useContext(DrawioAddress);
  const [open, setOpen] = useState(false);
  const [kind, setKind] = useState<Kind>("lonely-chart");
  const [where, setWhere] = useState<"page" | "document">("page");
  const [name, setName] = useState("");
  const [problem, setProblem] = useState("");
  const folder = folderOf(page);
  // Without draw.io nothing draws a diagram of its kind, in a page or in a document.
  const undrawn = kind === "drawio" && !drawio;
  const draw = (event: FormEvent) => {
    event.preventDefault();
    if (where === "page") {
      setOpen(false);
      setProblem("");
      return onDraw(kind);
    }
    const extension = DRAWN.find((info) => info.kind === kind)?.extensions[0] ?? "";
    const checked = checkPath(`${folder ? `${folder}/` : ""}${name.trim()}${extension}`);
    if ("problem" in checked) return setProblem(checked.problem);
    if (documents.some((one) => one.path.toLowerCase() === checked.path.toLowerCase())) return setProblem(t("`{path}` exists already. Choose another name, or embed it with ![[{path}]].", { path: checked.path }));
    setProblem("");
    inPlace?.open({ path: checked.path, onSaved: () => { onDrawn(checked.path); setOpen(false); setName(""); } });
  };
  return (
    <>
      {!open ? <button type="button" onClick={() => setOpen(true)}><Icon name="plus" />{t("Insert a diagram")}</button> : (
        <form onSubmit={draw}>
          <label>{t("Kind")} <select value={kind} autoFocus onChange={(event) => setKind(event.target.value as Kind)}>{DRAWN.map((info) => <option key={info.kind} value={info.kind}>{kindName(info.kind)}</option>)}</select></label>
          <fieldset className="choice">
            <legend>{t("Where it lives")}</legend>
            <label><input type="radio" name="diagram-place" checked={where === "page"} onChange={() => { setWhere("page"); setProblem(""); }} />{t("In this page")}</label>
            <label><input type="radio" name="diagram-place" checked={where === "document"} onChange={() => setWhere("document")} />{t("As a document of its own")}</label>
          </fieldset>
          {where === "document" && <label>{t("Name")} <input value={name} onChange={(event) => { setName(event.target.value); setProblem(""); }} required spellCheck={false} placeholder={t("How a payment is authorized")} /></label>}
          <button className="primary" disabled={undrawn && where === "page"}>{t("Draw it")}</button>
          <button type="button" className="quiet-button" onClick={() => { setOpen(false); setProblem(""); }}>{t("Cancel")}</button>
          <span className="quiet">{where === "page" ? t("Written in the text of this page, where the cursor is or at the end, and published with the page.")
            : folder ? rich("Saved in {folder}, and embedded where the cursor is, or at the end of the page.", { folder: <code>{folder}/</code> })
              : t("Saved in the top folder, and embedded where the cursor is, or at the end of the page.")}</span>
          {undrawn && <p className="notice">{t("draw.io is not connected to this wiki, so nothing here draws a draw.io diagram. One written as XML in the Markdown of the page is kept and found by the search, and it is drawn when draw.io is connected.")}</p>}
        </form>
      )}
      {problem && <p className="problem" role="alert">{problem}</p>}
    </>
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

function PagePreview({ path, content, turn, pending }: { path: string; content: string; turn: number; pending: Pending }) {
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
  return error ? <p className="problem" role="alert">{t("The preview stopped: {error}", { error })}</p> : <PageBody html={html} pending={pending} path={path} />;
}

/** The extensions of the files that a page can carry: images and the other files the wiki keeps. */
const ATTACHABLE = KINDS.filter((info) => isBytes(info.kind)).flatMap((info) => info.extensions).join(",");

/** The name a screenshot gets in the clipboard, which says nothing: every one is called the same. */
const NAMELESS = /^image\.\w+$/i;

/**
 * Where a file put in a page is kept: beside the page, under its own name. A picture that came
 * from the clipboard is named after the page and the moment, and a name already taken gets a number.
 */
function placeOf(file: File, page: string, taken: ReadonlySet<string>): { path: string } | { problem: string } {
  const extension = extensionOf(file.name).toLowerCase();
  if (!isBytes(kindOf(file.name))) {
    return { problem: t("{name} is not a kind of file the wiki keeps. It keeps {kinds}.", { name: file.name, kinds: ATTACHABLE.replaceAll(",", ", ") }) };
  }
  if (file.size > MAX_BYTES) return { problem: t("{name} has {size}. The wiki keeps a file of at most {most}.", { name: file.name, size: fileSize(file.size), most: fileSize(MAX_BYTES) }) };
  const stamp = new Date().toISOString().slice(0, 19).replace("T", " ").replaceAll(":", "");
  const name = NAMELESS.test(file.name) ? `${nameOf(page)} ${stamp}` : file.name.slice(0, -extension.length).replace(/[\\/\[\]|#^:*?"<>]+/g, " ").replace(/\s+/g, " ").trim() || nameOf(page);
  const folder = folderOf(page);
  for (let count = 1; count < 1000; count++) {
    const checked = checkPath(`${folder ? `${folder}/` : ""}${name}${count > 1 ? ` ${count}` : ""}${extension}`);
    if ("problem" in checked) return { problem: `${file.name}: ${checked.problem}` };
    if (!taken.has(checked.path.toLowerCase())) return { path: checked.path };
  }
  return { problem: t("{name} cannot be read.", { name: file.name }) };
}

/** An image or another file is chosen from the machine: the wiki has no editor for it. */
function FilePick({ path, kind, onPick }: { path: string; kind: Kind; onPick: (base64: string) => void }) {
  const [chosen, setChosen] = useState("");
  const [problem, setProblem] = useState("");
  const pick = (file: File | undefined) => {
    if (!file) return;
    base64(file).then((bytes) => { setChosen(bytes); setProblem(""); onPick(bytes); }, (reason: Error) => setProblem(reason.message));
  };
  const extension = extensionOf(path);
  return (
    <div className="screen">
      <label>{kind === "image" ? t("The image for {path}", { path }) : t("The file for {path}", { path })}<input type="file" accept={extension} onChange={(event) => pick(event.target.files?.[0])} /></label>
      {problem && <p className="problem" role="alert">{problem}</p>}
      {chosen && (kind === "image" ? <img className="picture" alt={t("The chosen file")} src={`data:${IMAGE_TYPES[extension]};base64,${chosen}`} /> : <FileCard path={path} content={chosen} />)}
    </div>
  );
}
