import { IMAGE_TYPES, type Kind, extensionOf, kindOf } from "@lonely-wiki/core/kinds";
import { memo, useContext, useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";

import { type WikiDocument, query } from "./api.ts";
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

/** A file that the person put in the page and that is saved with it: the wiki has no document for it yet. */
interface Waiting {
  node: HTMLElement;
  path: string;
}

interface Places {
  embeds: Place[];
  written: Written[];
  waiting: Waiting[];
}

/** The files that wait to be saved with the page, each at its path, in base64. */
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
    });
  }, [html, pending, onPlaces]);
  return <div ref={root} className="prose" dangerouslySetInnerHTML={{ __html: html }} />;
});

/** The text of a page as the server drew it, with each embed alive in its place. */
export function PageBody({ html, pending = NOTHING }: { html: string; pending?: Pending }) {
  const [{ embeds, written, waiting }, setPlaces] = useState<Places>({ embeds: [], written: [], waiting: [] });
  useEffect(() => {
    if (location.hash) document.getElementById(decodeURIComponent(location.hash.slice(1)))?.scrollIntoView();
  }, [html]);
  return (
    <>
      <Html html={html} pending={pending} onPlaces={setPlaces} />
      {waiting.map(({ node, path }) => createPortal(
        kindOf(path) === "image" ? <img className="picture" alt={fileName(path)} src={`data:${IMAGE_TYPES[extensionOf(path)]};base64,${pending[path]}`} />
          : <FileCard path={path} content={pending[path] ?? ""} />, node, `waiting:${path}`,
      ))}
      {embeds.map((place, index) => createPortal(<Embed {...place} />, place.node, `${index}:${place.path}:${place.revision}`))}
      {written.map(({ node, source }, index) => createPortal(
        <div className="figure"><DiagramView kind="mermaid" path="" title={t("Mermaid diagram")} content={source} links={[]} /></div>, node, `written:${index}`,
      ))}
    </>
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
        {inPlace && editsInPlace(kind) && <button type="button" className="quiet-button figure-edit" onClick={() => inPlace.open({ path })}><Icon name="edit" size={14} />{t("Edit")}</button>}
      </span>
    </span>
  );
}
