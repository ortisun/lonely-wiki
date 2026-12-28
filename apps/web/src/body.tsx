import { blockKind, diagramBlocks } from "@lonely-wiki/core/blocks";
import { IMAGE_TYPES, type Kind, extensionOf, isBytes, kindOf, nameOf } from "@lonely-wiki/core/kinds";
import { memo, useContext, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";

import { type OutgoingLink, type WikiDocument, query } from "./api.ts";
import { mermaidPlaces } from "./diagrams/blocks.ts";
import { DiagramsInPlace, editsInPlace } from "./diagrams/in-place.ts";
import { DiagramView, FileCard, fileName, fileType } from "./diagrams/view.tsx";
import { useApi } from "./hooks.ts";
import { Icon } from "./icons.tsx";
import { kindName } from "./kind-names.ts";
import { pageUrl } from "./router.tsx";
import { t } from "./words.ts";

interface Place {
  node: HTMLElement;
  path: string;
  kind: Kind;
  title: string;
  revision: string;
}

/** A diagram written in the text of the page itself, in a block of code named `mermaid`. */
interface Written {
  node: HTMLElement;
  source: string;
}

/** A diagram of another kind written in the text of the page, with its number among the diagrams of the page. */
interface Block extends Written {
  kind: Kind;
  index: number;
}

/** What lets a reader change a diagram of the page: the version and the text that they read. */
export interface PageRead { revision: number; content: string; mayPublish: boolean }

/** A file that the person put in the page, or a document made of one of its diagrams, that is saved with it: the wiki has no document for it yet. */
interface Waiting {
  node: HTMLElement;
  path: string;
}

interface Places {
  embeds: Place[];
  written: Written[];
  blocks: Block[];
  waiting: Waiting[];
}

/** What waits to be saved with the page, each at its path: a file in base64, and a document made of a diagram of the page as its text. */
export type Pending = Readonly<Record<string, string>>;

const NOTHING: Pending = {};

// React must not touch the HTML again while it is the same, or the embeds would lose their places.
const Html = memo(function Html({ html, pending, onPlaces }: { html: string; pending: Pending; onPlaces: (places: Places) => void }) {
  const root = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const all = <T,>(selector: string, read: (node: HTMLElement) => T): T[] => [...(root.current?.querySelectorAll<HTMLElement>(selector) ?? [])].map(read);
    // The server knows no document at the path of a file that waits, so it wrote a link to
    // nothing. The file is shown after that link, from the bytes that are here.
    const paths = new Map(Object.keys(pending).map((path) => [path.toLowerCase(), path]));
    const waiting = all("a.missing", (node) => {
      const path = paths.get((new URL((node as HTMLAnchorElement).href).searchParams.get("path") ?? "").toLowerCase());
      const next = node.nextElementSibling as HTMLElement | null;
      let holder = next?.classList.contains("waiting") ? next : null;
      node.hidden = path !== undefined;
      if (path === undefined) {
        holder?.remove();
        return null;
      }
      if (!holder) {
        holder = document.createElement("span");
        holder.className = "waiting";
        node.after(holder);
      }
      return { node: holder, path };
    }).filter((one) => one !== null);
    onPlaces({
      waiting,
      embeds: all(".embed", (node) => ({
        node, path: node.dataset.path ?? "", kind: node.dataset.kind as Kind, title: node.dataset.title ?? "", revision: node.dataset.revision ?? "",
      })),
      written: all(".mermaid-block", (node) => ({ node, source: node.dataset.source ?? "" })),
      // The server names the kind and the number of each block. A place that names neither is drawn as nothing.
      blocks: all(".diagram-block", (node) => {
        const [kind, index] = [blockKind(node.dataset.kind ?? ""), Number(node.dataset.block ?? "x")];
        return kind && Number.isInteger(index) && index >= 0 ? { node, kind, index, source: node.dataset.source ?? "" } : null;
      }).filter((one) => one !== null),
    });
  }, [html, pending, onPlaces]);
  return <div ref={root} className="prose" dangerouslySetInnerHTML={{ __html: html }} />;
});

/**
 * The text of a page as the server drew it, with each embed and each diagram alive in its
 * place. `path` is the page, for the diagrams written in its text: a story of the page finds
 * its files from there, and each diagram gets the line that says its kind. `links` are what
 * the page links to, a link of a diagram among them. `read` lets the reader edit a diagram.
 */
export function PageBody({ html, pending = NOTHING, path, links = NO_LINKS, read, followHash = true }: {
  html: string; followHash?: boolean; pending?: Pending; path?: string | undefined; links?: readonly OutgoingLink[]; read?: PageRead | undefined;
}) {
  const [{ embeds, written, blocks, waiting }, setPlaces] = useState<Places>({ embeds: [], written: [], blocks: [], waiting: [] });
  // The server draws a Mermaid diagram as it always did, without its number: it is found in the text of the page.
  const numbers = useMemo(
    () => (read ? mermaidPlaces(written.map((one) => one.source), diagramBlocks(read.content)) : written.map(() => null)),
    [written, read?.content],
  );
  useEffect(() => {
    if (followHash && location.hash) document.getElementById(decodeURIComponent(location.hash.slice(1)))?.scrollIntoView();
  }, [html, followHash]);
  return (
    <>
      <Html html={html} pending={pending} onPlaces={setPlaces} />
      {waiting.map(({ node, path: file }) => createPortal(
        kindOf(file) === "image" ? <img className="picture" alt={fileName(file)} src={`data:${IMAGE_TYPES[extensionOf(file)]};base64,${pending[file]}`} />
          : isBytes(kindOf(file)) ? <FileCard path={file} content={pending[file] ?? ""} />
            : <WaitingFigure path={file} content={pending[file] ?? ""} />, node, `waiting:${file}`,
      ))}
      {embeds.map((place, index) => createPortal(<Embed {...place} />, place.node, `${index}:${place.path}:${place.revision}`))}
      {written.map(({ node, source }, at) => createPortal(
        <WrittenFigure kind="mermaid" source={source} index={numbers[at] ?? null} path={path} links={links} read={read} />, node, `written:${at}`,
      ))}
      {blocks.map(({ node, kind, index, source }) => createPortal(
        <WrittenFigure kind={kind} source={source} index={index} path={path} links={links} read={read} />, node, `block:${index}`,
      ))}
    </>
  );
}

const NO_LINKS: readonly OutgoingLink[] = [];

/**
 * A diagram written in the text of the page: its figure, and under it the same line as under
 * an embedded diagram, with its kind, and Edit for whoever may propose a change of the page.
 * The text of a comment has no page, and draws its diagram alone, as it always did.
 */
function WrittenFigure({ kind, source, index, path, links, read }: {
  kind: Kind; source: string; index: number | null; path: string | undefined; links: readonly OutgoingLink[]; read: PageRead | undefined;
}) {
  const inPlace = useContext(DiagramsInPlace);
  return (
    <div className="figure">
      <DiagramView kind={kind} path={path ?? ""} title={kindName(kind)} content={source} links={links} block={index ?? undefined} />
      {path !== undefined && (
        <span className="figure-line">
          <span className="quiet">{kindName(kind)}</span>
          {inPlace && read && index !== null && (
            <button type="button" className="quiet-button figure-edit" data-edit-block={index} aria-label={t("Edit this diagram: {kind}", { kind: kindName(kind) })}
              onClick={() => inPlace.openBlock({ page: path, revision: read.revision, text: read.content, index, mayPublish: read.mayPublish })}>
              <Icon name="edit" size={14} />{t("Edit")}
            </button>
          )}
        </span>
      )}
    </div>
  );
}

/** A document made of a diagram of the page, which waits to be saved with it: drawn from the text that is here, as it will be embedded. */
function WaitingFigure({ path, content }: { path: string; content: string }) {
  const kind = kindOf(path);
  if (!kind) return null;
  return (
    <span className="figure">
      <DiagramView kind={kind} path={path} title={nameOf(path)} content={content} links={NO_LINKS} />
      <span className="figure-line"><strong>{nameOf(path)}</strong> <span className="quiet">{kindName(kind)}</span></span>
    </span>
  );
}

function Embed({ path, kind, title, revision }: Place) {
  const loaded = useApi<WikiDocument>(kind === "page" ? null : query("/document", { path, revision }));
  const inPlace = useContext(DiagramsInPlace);
  if (kind === "page") return <a className="embedded-page" href={pageUrl(path)}>{title}</a>;
  if (kind === "image") return <a href={pageUrl(path)}><img className="picture" alt={title} src={`/raw/${revision}`} /></a>;
  // A file is not opened by the wiki: the page gives its name, what it is and a way to save it.
  if (kind === "file") {
    return (
      <span className="file-card">
        <span className="file-mark"><Icon name="file" size={22} /></span>
        <span className="file-words"><a href={pageUrl(path)}>{fileName(path)}</a><span className="quiet">{fileType(path)}</span></span>
        <a className="button" href={`/raw/${revision}`} download={fileName(path)} aria-label={t("Download {name}", { name: fileName(path) })}><Icon name="download" />{t("Download")}</a>
      </span>
    );
  }
  return (
    <span className="figure">
      {loaded.error ? <span className="problem">{t("{title} could not be loaded: {error}", { title, error: loaded.error.message })}</span>
        : loaded.data ? <DiagramView {...loaded.data} /> : <span className="quiet diagram-wait">{t("Loading {title}…", { title })}</span>}
      <span className="figure-line">
        <a href={pageUrl(path)}>{title}</a> <span className="quiet">{kindName(kind)}</span>
        {inPlace && editsInPlace(kind) && <button type="button" className="quiet-button figure-edit" data-edit-embed={path} onClick={() => inPlace.open({ path })}><Icon name="edit" size={14} />{t("Edit")}</button>}
      </span>
    </span>
  );
}
