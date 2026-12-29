import { diagramBlock } from "@wiki-pp/core/blocks";
import { IMAGE_TYPES, KINDS, type Kind, MAX_BYTES, extensionOf, folderOf, isBytes, kindOf, nameOf } from "@wiki-pp/core/kinds";
import { checkPath } from "@wiki-pp/core/paths";
import { type FormEvent, Suspense, lazy, useCallback, useContext, useEffect, useMemo, useRef, useState } from "react";

import { ApiError, type DocumentEntry, type EditReport, type FullRevision, type Me, type WikiDocument, get, post, query, submit } from "./api.ts";
import { closing, lostOf, namesOf, namesWith } from "./attached.ts";
import { PageBody, type Pending } from "./body.tsx";
import { base64 } from "./bytes.ts";
import { Compare } from "./compare.tsx";
import { example as chartExample } from "./diagrams/chart-edit.ts";
import { Picker } from "./controls.tsx";
import { BlockDraw } from "./diagrams/block-edit.tsx";
import { DocumentPlace } from "./diagrams/document-place.tsx";
import { DrawioAddress } from "./diagrams/drawio.tsx";
import { DiagramEdit, hasCanvas } from "./diagrams/edit.tsx";
import { DiagramsInPlace, editsInPlace } from "./diagrams/in-place.ts";
import { type Made, blockForEmbed, editsOf, embedOf, isEmbedded, madeFrom, madeOf, stateOf, withWaiting } from "./diagrams/make-document.ts";
import { FileCard, TextPreview, fileSize } from "./diagrams/view.tsx";
import { useAction, useDebounced, useTitle } from "./hooks.ts";
import { Icon } from "./icons.tsx";
import { kindName } from "./kind-names.ts";
import { go, pageUrl, setUnsaved } from "./router.tsx";
import { Suggestions, useFound } from "./suggestions.tsx";
import { blank, fill, isTemplate } from "./templates.ts";
import { usePagePresence } from "./page-presence.tsx";
import { TogetherLine } from "./together-line.tsx";
import { others, useTogether } from "./together-state.ts";
import { Upload } from "./upload.tsx";
import { Field, Form } from "./validation.tsx";
import { type Drew, blocksOf, embedHeld, heldBlock, holdDiagram, putDiagram, putOnOwnLines } from "./visual/diagrams.ts";
import { useFigures } from "./visual/figures.ts";
import { type PageHandle, watched } from "./visual/handle.ts";
import { ModeSwitch, useEditorMode } from "./visual/mode.tsx";
import { plural, rich, t } from "./words.ts";

const ChartTools = lazy(() => import("./diagrams/chart-tools.tsx"));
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
  // The documents made of diagrams of the page. They are saved with the page, in the same
  // change, and until then they wait here and in the storage of this browser: the text that
  // the others have holds only their embeds, so a copy of the text alone would lose them.
  const madeKey = `lonely-wiki-made:${path}`;
  const [made, setMade] = useState<Made>(() => madeOf(stored(madeKey)));
  useEffect(() => {
    try {
      if (Object.keys(made).length) localStorage.setItem(madeKey, JSON.stringify(made));
      else localStorage.removeItem(madeKey);
    } catch {
      // The storage of the browser is full. The documents are still here, and leaving asks.
    }
  }, [made, madeKey]);
  // With others in the text, the text is with them, and a copy kept here would be one more version of it.
  const accompanied = joined && others(shared).length > 0;
  const inPlace = useContext(DiagramsInPlace);
  const [text] = useState(() => watched<PageHandle>());
  // The files put in a page while it is written. They are saved with the page, in the same
  // change, so a proposal carries the page and its files together.
  const [attached, setAttached] = useState<Pending>({});
  // A file is bytes and may have megabytes, so the browser keeps only the names of the files
  // that wait: after a reload the editor says which ones are missing.
  const attachedKey = `lonely-wiki-attached:${path}`;
  const [waited, setWaited] = useState(() => namesOf(stored(attachedKey)));
  useEffect(() => {
    try {
      if (waited.length) localStorage.setItem(attachedKey, JSON.stringify(waited));
      else localStorage.removeItem(attachedKey);
    } catch {
      // The storage of the browser is full or closed. The files are still here, and leaving asks.
    }
  }, [waited, attachedKey]);
  // A document or a file that waits is unsaved work, even when the text is the one that is published.
  const { unsaved, word } = closing({ changed, text: content, made, attached, accompanied });
  // The files that wait here, and the ones that waited before a reload and are in no browser now.
  const waiting = Object.keys(attached).filter((one) => isEmbedded(content, one));
  const lost = lostOf(waited, { text: content, attached, exists: (one) => documents.some((document) => document.path.toLowerCase() === one.toLowerCase()) });
  // What waits to be saved with the page: the files put in it, and the documents made of its diagrams.
  const pending = useMemo<Pending>(() => ({ ...attached, ...made }), [attached, made]);
  const [refusedFile, setRefusedFile] = useState("");
  const mode = useEditorMode();
  const live = usePagePresence(shared.me?.name ?? "", joined &&
    (kind === "page" || kind === "lonely-chart") ? shared.base : null, text, shared.people, path);
  // What the text shows by itself is counted on the button even while the suggestions are closed.
  // An embed of what waits to be saved with the page is not a link to nothing.
  const known = useMemo(() => withWaiting(documents, Object.keys(pending)), [documents, pending]);
  const found = useFound(path, content, known, kind === "page");
  const figures = useFigures(path, documents, pending);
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
  // A diagram leaves the page for a document only while one browser holds the page: the
  // document waits here until the save, and the others would see an embed of nothing.
  const offers = kind === "page" && !accompanied;
  // The diagram that is becoming a document, while the form asks where the document goes.
  const [making, setMaking] = useState<{ kind: Kind; content: string } | null>(null);
  /** Ask where the document of the diagram whose block starts at this place goes. The block is followed meanwhile. */
  const makeDocument = (from: number) => {
    const view = text.current?.view;
    const block = view && blocksOf(view.state).find((one) => one.start === from);
    if (!view || !block) return;
    holdDiagram(view, block.start);
    setMaking({ kind: block.kind, content: block.content });
  };
  // The button that opened the form is gone with its block, so the keys go to the text, after the embed.
  const moved = useRef(false);
  useEffect(() => {
    if (!making && moved.current) text.current?.view.focus();
    if (!making) moved.current = false;
  }, [making, text]);
  /** The way back while nothing is saved: the diagram is a block again where its embed stands, or where the caret is. */
  const putBack = (one: string) => {
    const [view, drawn, kindOfIt] = [text.current?.view, made[one], kindOf(one)];
    if (!view || drawn === undefined || !kindOfIt) return;
    const change = blockForEmbed(view.state.doc.toString(), one, kindOfIt, drawn);
    if (change) view.dispatch({ changes: change, selection: { anchor: change.from }, scrollIntoView: true });
    else putOnOwnLines(view, diagramBlock(kindOfIt, drawn));
    forget(one);
    view.focus();
  };
  const forget = (one: string) => setMade((before) => Object.fromEntries(Object.entries(before).filter(([waiting]) => waiting !== one)));
  // What is said of each document: that it waits, or that nothing shows it. One whose diagram is
  // a block of the text again, as after an undo, is kept without a word, since a redo embeds it again.
  const said = useMemo(
    () => Object.entries(made).map(([one, drawn]) => [one, stateOf(content, one, drawn)] as const).filter(([, state]) => state !== "back"),
    [made, content],
  );
  const attach = async (files: readonly File[]) => {
    setRefusedFile("");
    const taken = new Set([...documents.map((one) => one.path.toLowerCase()), ...Object.keys(pending).map((one) => one.toLowerCase())]);
    for (const file of files) {
      const place = placeOf(file, path, taken);
      if ("problem" in place) { setRefusedFile(place.problem); continue; }
      taken.add(place.path.toLowerCase());
      const bytes = await base64(file).catch((reason: Error) => { setRefusedFile(reason.message); return null; });
      if (bytes === null) continue;
      setAttached((before) => ({ ...before, [place.path]: bytes }));
      setWaited((before) => namesWith(before, place.path));
      // A file that is attached again after a reload has its embed in the text already.
      const view = text.current?.view;
      if (!view || !isEmbedded(view.state.doc.toString(), place.path)) text.current?.insert(`![[${place.path}]]`);
    }
  };
  useEffect(() => {
    if (!within) setUnsaved(unsaved);
    try {
      if (changed && !accompanied) localStorage.setItem(draftKey, JSON.stringify({ base: from, content }));
      else localStorage.removeItem(draftKey);
    } catch {
      // The storage of the browser is full. The text is still on the screen, and leaving asks.
    }
  }, [changed, unsaved, content, draftKey, from, within, accompanied]);
  useEffect(() => () => { if (!within) setUnsaved(false); }, [within]);
  // What refused the last attempt may be what the person just corrected.
  useEffect(clear, [clear, content]);

  const [readingFile, setReadingFile] = useState(false);
  const [picked, setPicked] = useState(false);
  // A save waits for the shared text to arrive or the file to finish reading.
  const waits = shared.stage === "away" || readingFile || (isBytes(kind) && !content && !picked);
  const save = (publish: boolean) => run(async () => {
    if (waits) return;
    const words = message.trim() || (isNew ? t("Create {path}", { path }) : t("Edit {path}", { path }));
    // A file or a document whose embed was erased from the text is not saved: nothing would show it.
    const files = editsOf(pending, content);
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
    localStorage.removeItem(madeKey);
    localStorage.removeItem(attachedKey);
    if (!within) setUnsaved(false);
    onSaved(result);
  });
  const discard = () => {
    localStorage.removeItem(draftKey);
    // With others in the text, the embed of a document that waits stays with them, so the document is kept for the next time.
    // So is the name of a file that waits, which is all that is kept of it: the next time, the editor says that it is missing.
    if (!accompanied) {
      localStorage.removeItem(madeKey);
      localStorage.removeItem(attachedKey);
    }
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
      <Form className="editor-bar" onSubmit={(event) => { event.preventDefault(); void save(opened.may_publish); }}>
        <h1>{isNew ? t("New: {path}", { path }) : path}</h1>
        {kind === "page" && <ModeSwitch mode={mode} found={found.links.length + found.places.length} />}
        <input aria-label={t("What changed and why")} placeholder={t("What changed and why")} value={message} maxLength={2000}
          onChange={(event) => setMessage(event.target.value)} />
        {opened.may_publish && <button className="primary" disabled={busy || waits || (!unsaved && !isNew)}>{t("Publish")}</button>}
        <button type="button" className={opened.may_publish ? "" : "primary"} disabled={busy || waits || (!unsaved && !isNew)} onClick={() => void save(false)}>{t("Propose")}</button>
        {/* With others in the text, closing the editor discards no text: it stays with them. A file that waits is discarded. */}
        <button type="button" className="quiet-button" onClick={discard}>{word === "close" ? t("Close") : word === "leave" ? t("Leave|the editor") : t("Discard")}</button>
      </Form>
      {live.controls}
      <TogetherLine shared={shared} listed={live.listed} />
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
      {said.length > 0 && (
        <div className="notice made">
          {said.map(([one, state]) => (
            <p key={one}>
              <span role="status">{state === "waits"
                ? rich("{path} is a document now. It waits for this page, and is saved with it, in the same change.", { path: <code>{one}</code> })
                : rich("{path} is not embedded in the text any more, so it is not saved with this page.", { path: <code>{one}</code> })}</span>
              <button type="button" aria-label={t("Put {path} back in the page", { path: one })} onClick={() => putBack(one)}>{t("Put it back in the page")}</button>
              {state === "loose" && <button type="button" className="quiet-button" aria-label={t("Forget {path}", { path: one })} onClick={() => forget(one)}>{t("Forget it")}</button>}
            </p>
          ))}
        </div>
      )}
      {waiting.length > 0 && (
        <p className="notice" role="status">{plural(waiting.length,
          "{files} waits for this page, and is saved with it, in the same change. The browser does not keep a file that waits: if this page is closed or loaded again first, attach it again.",
          "{files} wait for this page, and are saved with it, in the same change. The browser does not keep a file that waits: if this page is closed or loaded again first, attach them again.",
          { files: waiting.join(", ") })}</p>
      )}
      {lost.length > 0 && (
        <p className="notice" role="status">{plural(lost.length,
          "{files} waited for this page and was not saved, and the browser did not keep it. The page embeds nothing in its place: attach the file again, or erase its embed from the text.",
          "{files} waited for this page and were not saved, and the browser did not keep them. The page embeds nothing in their place: attach the files again, or erase their embeds from the text.",
          { files: lost.join(", ") })}</p>
      )}
      {kind === "page" && !within && (
        <div className="editor-tools">
          {inPlace && <InsertDiagram page={path} documents={known} onDrawn={(drawn) => text.current?.insert(`![[${drawn}]]`)}
            onDraw={(drawn) => setDrawing({ kind: drawn, content: blank(`${nameOf(path)}${KINDS.find((info) => info.kind === drawn)?.extensions[0] ?? ""}`), was: null })} />}
          {inPlace && <button type="button" onClick={() => text.current?.insert(diagramBlock("lonely-chart", chartExample))}>{t("Insert chart++ example")}</button>}
          <label className="button attach">
            <Icon name="attach" />{t("Attach a file")}
            <input type="file" multiple accept={ATTACHABLE} onChange={(event) => { void attach([...(event.target.files ?? [])]); event.target.value = ""; }} />
          </label>
          <span className="quiet attach-hint">{t("Or paste an image, or drop a file, in the text.")}</span>
        </div>
      )}
      {kind === "lonely-chart" && <Suspense fallback={null}><ChartTools text={text} /></Suspense>}
      {kind === "page" && <Suspense fallback={null}><FormatBar text={text} documents={documents} /></Suspense>}
      {refusedFile && <p className="problem editor-problem" role="alert">{refusedFile}</p>}
      {hasCanvas(kind) ? <DiagramEdit kind={kind} content={draft ?? opened.content} onChange={setContent} />
        : isBytes(kind) ? <FilePick path={path} kind={kind} chosen={content} original={opened.content} picked={picked}
            onPick={(bytes) => { setPicked(bytes !== null); setContent(bytes ?? opened.content); }}
            disabled={busy || readingFile} onReading={setReadingFile} />
          : (
            <div className="edit-sides">
              <Suspense fallback={<p className="quiet">{t("Loading the editor…")}</p>}>
                {/* The text of a session arrives first, so that the editor opens with what the others wrote. */}
                {shared.stage === "opening" ? <p className="quiet">{t("Loading the editor…")}</p> : (
                  <TextEditor key={session ? "together" : "alone"} content={draft ?? opened.content} label={t("The text of {path}", { path })} plain={kind !== "page"} documents={documents} handle={text}
                    visual={kind === "page" && mode.visual} figures={figures} page={path} onDiagram={kind === "page" ? editDiagram : undefined}
                    onDocument={offers ? makeDocument : undefined}
                    together={session?.binding} onChange={setContent} onFiles={kind === "page" ? (files) => void attach(files) : undefined} />
                )}
              </Suspense>
              {(kind !== "page" || mode.preview) && <div className="preview" aria-label={t("Preview")}>
                {kind === "page" ? <PagePreview path={path} content={content} turn={inPlace?.turn ?? 0} pending={pending} /> : <TextPreview kind={kind} path={path} title={opened.title} content={content} />}
              </div>}
              {live.layer}
              {kind === "page" && mode.suggestions && <Suggestions path={path} content={found.settled} links={found.links} places={found.places} documents={documents} text={text} sources={papers} />}
            </div>
          )}
      {drawing && (
        <BlockDraw kind={drawing.kind} page={path} content={drawing.content} existing={drawing.was !== null} documents={documents} waiting={Object.keys(pending)}
          onDocument={offers ? (place, drawn) => {
            // A drawing that is too large for the page: its embed goes where the block is, or where a new diagram would go.
            const view = text.current?.view;
            if (!view) return undefined;
            const change = drawing.was === null ? null : embedHeld(view.state, drawing.kind, place);
            if (change) view.dispatch(change.spec);
            else {
              putOnOwnLines(view, embedOf(place), drawing.was === null ? undefined : heldBlock(view.state, drawing.kind).at);
              holdDiagram(view, null);
            }
            setMade((before) => madeFrom(before, place, drawn));
            setDrawing(null);
            return undefined;
          } : undefined}
          onClose={() => { if (text.current) holdDiagram(text.current.view, null); setDrawing(null); }}
          onDone={(drawn, how) => {
            const view = text.current?.view;
            if (view && putDiagram(view, { ...drawing, content: drawn }, how) === "changed") return "changed";
            setDrawing(null);
            return "done";
          }} />
      )}
      {making && (
        <DocumentPlace over kind={making.kind} page={path} content={making.content} documents={documents} waiting={Object.keys(pending)}
          onClose={() => { if (text.current) holdDiagram(text.current.view, null); setMaking(null); }}
          onMade={(place) => {
            const view = text.current?.view;
            const change = view && embedHeld(view.state, making.kind, place);
            if (!view || !change) return t("This diagram is no longer in the text of the page, so there is nothing to make a document of.");
            view.dispatch(change.spec);
            setMade((before) => madeFrom(before, place, change.content));
            moved.current = true;
            setMaking(null);
            return undefined;
          }} />
      )}
    </Root>
  );
}

/** What the storage of the browser keeps under a key, or null when it refuses. */
function stored(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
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
        <Form onSubmit={draw}>
          <Picker label={t("Kind")} value={kind} autoFocus onChange={(value) => setKind(value as Kind)}
            options={DRAWN.map(({kind}) => ({ value: kind, label: kindName(kind), icon: "graph" }))} />
          <fieldset className="choice">
            <legend>{t("Where it lives")}</legend>
            <label><input type="radio" name="diagram-place" checked={where === "page"} onChange={() => { setWhere("page"); setProblem(""); }} />{t("In this page")}</label>
            <label><input type="radio" name="diagram-place" checked={where === "document"} onChange={() => setWhere("document")} />{t("As a document of its own")}</label>
          </fieldset>
          {where === "document" && <label>{t("Name")} <Field value={name} onChange={(event) => { setName(event.target.value); setProblem(""); }} required spellCheck={false} placeholder={t("How a payment is authorized")} /></label>}
          <button className="primary" disabled={undrawn && where === "page"}>{t("Draw it")}</button>
          <button type="button" className="quiet-button" onClick={() => { setOpen(false); setProblem(""); }}>{t("Cancel")}</button>
          <span className="quiet">{where === "page" ? t("Written in the text of this page, where the cursor is or at the end, and published with the page.")
            : folder ? rich("Saved in {folder}, and embedded where the cursor is, or at the end of the page.", { folder: <code>{folder}/</code> })
              : t("Saved in the top folder, and embedded where the cursor is, or at the end of the page.")}</span>
          {undrawn && <p className="notice">{t("draw.io is not connected to this wiki, so nothing here draws a draw.io diagram. One written as XML in the Markdown of the page is kept and found by the search, and it is drawn when draw.io is connected.")}</p>}
        </Form>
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

export function PagePreview({ path, content, turn, pending }: { path: string; content: string; turn: number; pending: Pending }) {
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
function FilePick({ path, kind, chosen, original, picked, disabled, onPick, onReading }: {
  path: string; kind: Kind; chosen: string; original: string; disabled: boolean;
  picked: boolean; onPick: (base64: string | null) => void; onReading: (reading: boolean) => void;
}) {
  const [problem, setProblem] = useState("");
  const extension = extensionOf(path);
  const pick = async (files: File[]) => {
    const file = files[0];
    if (!file || files.length !== 1 || extensionOf(file.name) !== extension) {
      setProblem(t("Choose one {format} file.", { format: extension }));
      return;
    }
    if (file.size > MAX_BYTES) {
      setProblem(t("{name} has {size}. The wiki keeps a file of at most {most}.", { name: file.name, size: fileSize(file.size), most: fileSize(MAX_BYTES) }));
      return;
    }
    onReading(true);
    setProblem("");
    try {
      onPick(await base64(file));
    } catch {
      setProblem(t("{name} cannot be read.", { name: file.name }));
    } finally {
      onReading(false);
    }
  };
  const title = kind === "image" ? t("The image for {path}", { path }) : t("The file for {path}", { path });
  return (
    <div className="screen file-pick stack">
      <h2>{title}</h2>
      <Upload label={title} disabled={disabled} accept={extension} onFiles={pick}
        hint={t("{format} up to {size}", { format: extension.slice(1).toUpperCase(), size: fileSize(MAX_BYTES) })} />
      {problem && <p className="problem" role="alert">{problem}</p>}
      {(chosen || picked) && <div className="file-preview" role="status">
        {kind === "image" ? <img className="picture" alt={t("The chosen file")} src={`data:${IMAGE_TYPES[extension]};base64,${chosen}`} /> : <FileCard path={path} content={chosen} />}
        {(chosen !== original || (picked && !original)) && <button type="button" disabled={disabled} onClick={() => { onPick(null); setProblem(""); }}>
          <Icon name="close" />{original ? t("Restore") : t("Remove")}
        </button>}
      </div>}
    </div>
  );
}
