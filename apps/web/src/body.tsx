import type { Kind } from "@lonely-wiki/core/kinds";
import { memo, useContext, useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";

import { type WikiDocument, query } from "./api.ts";
import { DiagramsInPlace, editsInPlace } from "./diagrams/in-place.ts";
import { DiagramView } from "./diagrams/view.tsx";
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

interface Places {
  embeds: Place[];
  written: Written[];
}

// React must not touch the HTML again while it is the same, or the embeds would lose their places.
const Html = memo(function Html({ html, onPlaces }: { html: string; onPlaces: (places: Places) => void }) {
  const root = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const all = <T,>(selector: string, read: (node: HTMLElement) => T): T[] => [...(root.current?.querySelectorAll<HTMLElement>(selector) ?? [])].map(read);
    onPlaces({
      embeds: all(".embed", (node) => ({
        node, path: node.dataset.path ?? "", kind: node.dataset.kind as Kind, title: node.dataset.title ?? "", revision: node.dataset.revision ?? "",
      })),
      written: all(".mermaid-block", (node) => ({ node, source: node.dataset.source ?? "" })),
    });
  }, [html, onPlaces]);
  return <div ref={root} className="prose" dangerouslySetInnerHTML={{ __html: html }} />;
});

/** The text of a page as the server drew it, with each embed alive in its place. */
export function PageBody({ html }: { html: string }) {
  const [{ embeds, written }, setPlaces] = useState<Places>({ embeds: [], written: [] });
  useEffect(() => {
    if (location.hash) document.getElementById(decodeURIComponent(location.hash.slice(1)))?.scrollIntoView();
  }, [html]);
  return (
    <>
      <Html html={html} onPlaces={setPlaces} />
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
