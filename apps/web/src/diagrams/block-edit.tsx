// The editor of a diagram written in the text of a page. It opens over the page, with the
// canvas of its kind, or with its text beside the drawing for a Mermaid diagram and a story.
// Over the page that is read, saving is a change of the page with that block replaced, through
// the ordinary path of a change. Over the editor of a page, Done writes the block in the text,
// and nothing is published until the page is.
import { diagramBlock, diagramBlocks } from "@wiki-pp/core/blocks";
import { type Kind, nameOf } from "@wiki-pp/core/kinds";
import { Component, type ReactNode, Suspense, lazy, useEffect, useRef, useState } from "react";

import { ApiError, type DocumentEntry, type EditReport, type WikiDocument, get, query, submit } from "../api.ts";
import { Compare } from "../compare.tsx";
import type { Saved } from "../edit.tsx";
import { useAction } from "../hooks.ts";
import { kindName } from "../kind-names.ts";
import { pageUrl } from "../router.tsx";
import { rich, t } from "../words.ts";
import { type BlockRead, blockAgain, isTooLarge, replaceBlock, sizeOf } from "./blocks.ts";
import { DocumentPlace } from "./document-place.tsx";
import { embedForBlock } from "./make-document.ts";
import { DiagramEdit, hasCanvas } from "./edit.tsx";
import type { BlockRequest } from "./in-place.ts";
import { Dialog } from "./shell.tsx";
import { fileSize } from "./size.ts";
import { TextPreview } from "./view.tsx";

import type { PageHandle } from "../visual/handle.ts";

const ChartTools = lazy(() => import("./chart-tools.tsx"));
const TextEditor = lazy(() => import("../text-editor.tsx"));

/** The canvas of a kind, or the text of the diagram beside its drawing. Later values of `content` are ignored. */
function BlockCanvas({ kind, page, content, documents, onChange }: {
  kind: Kind; page: string; content: string; documents: readonly DocumentEntry[]; onChange: (content: string) => void;
}) {
  const [now, setNow] = useState(content);
  const handle = useRef<PageHandle | null>(null);
  const label = t("The text of the diagram");
  const text = (preview: boolean) => (
    <div className="edit-sides">
      <Suspense fallback={<p className="quiet">{t("Loading the editor…")}</p>}>
        <TextEditor handle={handle} content={content} label={label} plain documents={documents} onChange={(written) => { setNow(written); onChange(written); }} />
      </Suspense>
      {preview && <div className="preview" aria-label={t("Preview")}><TextPreview kind={kind} path={page} title={kindName(kind)} content={now} /></div>}
    </div>
  );
  if (!hasCanvas(kind)) return <>
    {kind === "lonely-chart" && <Suspense fallback={null}><ChartTools text={handle} /></Suspense>}
    {text(true)}
  </>;
  // A drawing that its canvas cannot open is still text, and its text is where it is corrected.
  return (
    <CanvasGuard text={(error) => (
      <>
        <p className="notice" role="alert">{t("The editor of this kind cannot open the diagram, so its text is here to be corrected. {error}", { error })}</p>
        {text(false)}
      </>
    )}>
      <DiagramEdit kind={kind} content={content} onChange={onChange} />
    </CanvasGuard>
  );
}

class CanvasGuard extends Component<{ text: (error: string) => ReactNode; children: ReactNode }, { error: Error | null }> {
  override state = { error: null as Error | null };
  static getDerivedStateFromError(error: Error) {
    return { error };
  }
  override render() {
    return this.state.error ? this.props.text(this.state.error.message) : this.props.children;
  }
}

/** In a dialog, Escape closes it when nothing would be lost and the key was not for the drawing. */
const escapes = (changed: boolean, onClose: () => void) => (event: React.KeyboardEvent) => {
  if (event.key === "Escape" && !changed && !(event.target as Element).closest(".edit-sides, .edit-split, .edit-canvas")) onClose();
};

/** The keys go to the editor at once, unless its text or its canvas already took them. */
function useFocus() {
  const root = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!root.current?.contains(document.activeElement)) root.current?.focus();
  }, []);
  return root;
}

/** What the page became while its diagram was drawn: the block as it is now, or nothing when it is gone. */
interface Other { now: WikiDocument; still: boolean; theirs: string | null }

/**
 * The editor of a diagram of the page that is read. Saving publishes or proposes a change of
 * the page: its text with this block replaced, over the version that the reader had, so that
 * it is joined with what others changed meanwhile, or refused, as any edit of the page.
 */
export function BlockSave({ request, documents, onClose, onSaved }: {
  request: BlockRequest; documents: readonly DocumentEntry[]; onClose: () => void;
  /** Called with what the save did, and with the path of the document that the diagram became, when it did. */
  onSaved: (saved: Saved, document?: string) => void;
}) {
  const { page, mayPublish } = request;
  const [first] = useState(() => diagramBlocks(request.text)[request.index]);
  // The version of the page that the diagram goes in, and the block that it replaces there.
  const [over, setOver] = useState<{ revision: number; text: string; was: BlockRead } | null>(
    () => (first ? { revision: request.revision, text: request.text, was: { kind: first.kind, content: first.content, index: request.index } } : null),
  );
  const [content, setContent] = useState(first?.content ?? "");
  const [message, setMessage] = useState("");
  const [other, setOther] = useState<Other | null>(null);
  const [copied, setCopied] = useState(false);
  const { busy, error, run, clear } = useAction();
  const root = useFocus();
  // A drawing that is too large for the page is saved as a document, which the page embeds:
  // the form asks where it goes, and then the path is kept for the save.
  const [asks, setAsks] = useState(false);
  const [place, setPlace] = useState<string | null>(null);
  useEffect(() => { clear(); setAsks(false); }, [clear, content]);
  if (!first || !over) {
    return (
      <Dialog label={t("Edit a diagram of {name}", { name: nameOf(page) })}>
        <div className="dialog-wait" onKeyDown={(event) => { if (event.key === "Escape") onClose(); }}>
          <p className="problem" role="alert">{t("This diagram is no longer in the page. Open the page again.")}</p>
          <div className="actions"><button onClick={onClose}>{t("Close")}</button></div>
        </div>
      </Dialog>
    );
  }
  const kind = first.kind;
  const changed = content !== first.content;
  const save = (publish: boolean) => run(async () => {
    if (isTooLarge(content) && place === null) {
      setAsks(true);
      throw new Error(tooLargeHere(content));
    }
    const block = blockAgain(over.text, over.was);
    if (!block) throw new Error(t("This diagram is no longer in the page. Open the page again."));
    const words = message.trim() || t("Edit a diagram of {path}", { path: page });
    const write = (path: string, written: string, base: number | null) => ({ action: "write" as const, path, content: written, base_revision: base });
    // As a document, the drawing and the page with its embed are one change, so neither is saved without the other.
    const change = place === null ? null : embedForBlock(over.text, block, place);
    const edits = place === null || !change ? [write(page, replaceBlock(over.text, block, content), over.revision)]
      : [write(page, over.text.slice(0, change.from) + change.insert + over.text.slice(change.to), over.revision), write(place, content, null)];
    const result = await submit(words, edits, publish).catch(async (reason: unknown) => {
      const reports = reason instanceof ApiError && Array.isArray(reason.details) ? reason.details as EditReport[] : [];
      if (reports.some((one) => one.conflict)) {
        // Someone changed the page in the same place. The diagram is looked for in what the page is now.
        const now = await get<WikiDocument>(query("/document", { path: page }));
        const same = diagramBlocks(now.content)[over.was.index];
        setOther({ now, still: blockAgain(now.content, over.was) !== null, theirs: same?.kind === kind ? same.content : null });
      }
      throw reason;
    });
    onSaved(result, place ?? undefined);
  });
  /** Go on from the page as it is now: the diagram replaces the block that is there. */
  const goOn = (now: WikiDocument, was: BlockRead) => {
    setOver({ revision: now.revision, text: now.content, was });
    setOther(null);
    clear();
  };
  const name = kindName(kind);
  return (
    <Dialog label={t("Edit a diagram of {name}", { name: nameOf(page) })}>
      <div className="editor" ref={root} tabIndex={-1} onKeyDown={escapes(changed, onClose)}>
        <form className="editor-bar" onSubmit={(event) => { event.preventDefault(); void save(mayPublish); }}>
          <h1>{t("{kind} of {page}", { kind: name, page: nameOf(page) })}</h1>
          <input aria-label={t("What changed and why")} placeholder={t("What changed and why")} value={message} maxLength={2000}
            onChange={(event) => setMessage(event.target.value)} />
          {mayPublish && <button className="primary" disabled={busy || !changed}>{t("Publish")}</button>}
          <button type="button" className={mayPublish ? "" : "primary"} disabled={busy || !changed} onClick={() => void save(false)}>{t("Propose")}</button>
          <button type="button" className="quiet-button" onClick={onClose}>{changed ? t("Discard") : t("Close")}</button>
        </form>
        {error && !other && <pre className="problem editor-problem" role="alert">{error}</pre>}
        {asks && error && !other && (
          <DocumentPlace kind={kind} page={page} content={content} documents={documents} waiting={NONE}
            onMade={(path) => { setPlace(path); setAsks(false); clear(); root.current?.focus(); return undefined; }}
            onClose={() => { setAsks(false); clear(); root.current?.focus(); }} />
        )}
        {place !== null && !asks && (
          <p className="notice" role="status">{rich("This diagram is saved as the document {path}, which the page embeds in its place. Publish or propose to save both, in one change.", { path: <code>{place}</code> })}
            <button type="button" onClick={() => setPlace(null)}>{t("Keep it in the page")}</button></p>
        )}
        {other && (
          <section className="conflict" aria-label={t("Changed meanwhile")}>
            {other.still ? (
              <>
                <p role="alert">{rich("<strong>{author} changed the page while you drew,</strong> close to this diagram. Nothing was saved. The diagram itself is as you found it.", { author: other.now.author, strong: (words) => <strong>{words}</strong> })}</p>
                <div className="actions">
                  <button type="button" onClick={() => goOn(other.now, over.was)}>{t("Put my diagram in the page as it is now: let me save")}</button>
                  <a href={pageUrl(page)} target="_blank" rel="noreferrer">{t("Open the current version beside")}</a>
                </div>
              </>
            ) : other.theirs !== null ? (
              <>
                <p role="alert">{rich("<strong>{author} changed this diagram while you drew.</strong> Nothing was saved. This is what changed:", { author: other.now.author, strong: (words) => <strong>{words}</strong> })}</p>
                <Compare kind={kind} path={page} title={name} before={over.was.content} after={other.theirs} />
                <div className="actions">
                  <button type="button" onClick={() => goOn(other.now, { ...over.was, content: other.theirs as string })}>{t("Replace their diagram with mine: let me save")}</button>
                  <a href={pageUrl(page)} target="_blank" rel="noreferrer">{t("Open the current version beside")}</a>
                </div>
              </>
            ) : (
              <>
                <p role="alert">{rich("<strong>{author} changed the page while you drew,</strong> and this diagram is no longer where it was. Nothing was saved.", { author: other.now.author, strong: (words) => <strong>{words}</strong> })}</p>
                <div className="actions">
                  <button type="button" onClick={() => void navigator.clipboard.writeText(diagramBlock(kind, content)).then(() => setCopied(true), () => undefined)}>{copied ? t("Copied") : t("Copy my diagram, to put it in the page")}</button>
                  <a href={pageUrl(page)} target="_blank" rel="noreferrer">{t("Open the current version beside")}</a>
                </div>
              </>
            )}
          </section>
        )}
        <BlockCanvas kind={kind} page={page} content={first.content} documents={documents} onChange={setContent} />
      </div>
    </Dialog>
  );
}

/** What is said of a diagram that is too large for a page, with the way out. */
const tooLarge = (content: string): string =>
  t("This diagram has {size}, and a diagram written in the text of a page has 1 MiB at most. Draw it as a document of its own, and embed it in the page.", { size: fileSize(sizeOf(content).bytes) });

/** The same, where the way out is at hand: the form under it makes the drawing a document. */
const tooLargeHere = (content: string): string =>
  t("This diagram has {size}, and a diagram written in the text of a page has 1 MiB at most. Make it a document, which takes 8 MiB: the page embeds it.", { size: fileSize(sizeOf(content).bytes) });

const NONE: readonly string[] = [];

/**
 * The editor of a diagram over the editor of its page: a new diagram, or the one of a block.
 * Done gives the drawing to the page that is written, and answers "changed" when someone else
 * changed that same block meanwhile: then the person chooses what to do with the two drawings.
 */
export function BlockDraw({ kind, page, content, existing, documents, waiting = NONE, onDone, onDocument, onClose }: {
  kind: Kind; page: string; content: string;
  /** Whether the diagram is already in the page. A new one is written at Done even as it started. */
  existing: boolean; documents: readonly DocumentEntry[];
  /** The paths of what already waits to be saved with the page. */
  waiting?: readonly string[];
  onDone: (content: string, how?: "replace" | "after") => "done" | "changed";
  /**
   * Make the drawing a document at this path, which the page embeds, when it is too large for
   * the page. Answers what is wrong, if anything. Without it the dialog only says the size.
   */
  onDocument?: ((path: string, content: string) => string | undefined) | undefined;
  onClose: () => void;
}) {
  const [now, setNow] = useState(content);
  const [asked, setAsked] = useState(false);
  const root = useFocus();
  const changed = now !== content;
  const name = kindName(kind);
  const [problem, setProblem] = useState("");
  useEffect(() => setProblem(""), [now]);
  const done = (how?: "replace" | "after") => {
    if (isTooLarge(now)) return setProblem(onDocument ? tooLargeHere(now) : tooLarge(now));
    if (onDone(now, how) === "changed") setAsked(true);
  };
  return (
    <Dialog label={existing ? t("Edit a diagram of {name}", { name: nameOf(page) }) : t("Draw a diagram in {name}", { name: nameOf(page) })}>
      <div className="editor" ref={root} tabIndex={-1} onKeyDown={escapes(changed, onClose)}>
        <form className="editor-bar" onSubmit={(event) => { event.preventDefault(); done(); }}>
          <h1>{t("{kind} of {page}", { kind: name, page: nameOf(page) })}</h1>
          <span className="quiet editor-bar-note">{t("It is written in the text of the page, and published with the page.")}</span>
          <button className="primary" disabled={asked || (existing && !changed)}>{t("Done|with the diagram")}</button>
          <button type="button" className="quiet-button" onClick={onClose}>{changed ? t("Discard") : t("Close")}</button>
        </form>
        {problem && <pre className="problem editor-problem" role="alert">{problem}</pre>}
        {problem && onDocument && (
          <DocumentPlace kind={kind} page={page} content={now} documents={documents} waiting={waiting} onMade={(path) => onDocument(path, now)}
            onClose={() => { setProblem(""); root.current?.focus(); }} />
        )}
        {asked && (
          <section className="conflict" aria-label={t("Changed meanwhile")}>
            <p role="alert">{rich("<strong>Someone changed this diagram in the page while you drew.</strong> Nothing was written yet.", { strong: (words) => <strong>{words}</strong> })}</p>
            <div className="actions">
              <button type="button" onClick={() => done("replace")}>{t("Replace their diagram with mine")}</button>
              <button type="button" onClick={() => done("after")}>{t("Keep theirs, and put mine after it")}</button>
            </div>
          </section>
        )}
        <BlockCanvas kind={kind} page={page} content={content} documents={documents} onChange={setNow} />
      </div>
    </Dialog>
  );
}
