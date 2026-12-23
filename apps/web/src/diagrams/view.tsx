// One way to look at a diagram of any kind: in its own page, in a page that embeds it, and in
// the comparison of two versions. Each kind loads its library only when one is on the screen.
import { FILE_TYPES, IMAGE_TYPES, type Kind, extensionOf } from "@lonely-wiki/core/kinds";
import { Component, type ReactNode, Suspense, createContext, lazy, useContext, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";

import { type OutgoingLink, type Story, get, post, query } from "../api.ts";
import { Icon } from "../icons.tsx";
import { pageUrl } from "../router.tsx";
import { useScreenTheme } from "../theme.ts";
import { locale, t } from "../words.ts";

const ExcalidrawView = lazy(() => import("./excalidraw-view.tsx"));
const BpmnView = lazy(() => import("./bpmn-view.tsx"));
const MermaidView = lazy(() => import("./mermaid-view.tsx"));
const DrawioView = lazy(() => import("./drawio.tsx").then((module) => ({ default: module.DrawioView })));

/** A visitor sees only what is published, so the server takes the story from the wiki and not from them. */
export const Visiting = createContext(false);

export interface DiagramProps {
  kind: Kind;
  path: string;
  title: string;
  content: string;
  links: readonly OutgoingLink[];
}

export function DiagramView(props: DiagramProps) {
  return (
    <Guard key={props.content} what={props.title}>
      <Suspense fallback={<p className="quiet diagram-wait">{t("Loading the diagram…")}</p>}>
        <Drawn {...props} />
      </Suspense>
    </Guard>
  );
}

function Drawn({ kind, path, title, content, links }: DiagramProps) {
  switch (kind) {
    case "lonely-chart": return <StoryView path={path} title={title} content={content} />;
    case "mermaid": return <MermaidView title={title} content={content} />;
    case "excalidraw": return <ExcalidrawView title={title} content={content} links={links} />;
    case "bpmn": return <BpmnView title={title} content={content} links={links} />;
    case "drawio": return <DrawioView title={title} content={content} />;
    case "image": return <img className="picture" alt={title} src={`data:${IMAGE_TYPES[extensionOf(path)]};base64,${content}`} />;
    case "file": return <FileCard path={path} content={content} />;
    case "page": return <pre className="source">{content}</pre>;
  }
}

/** The last part of a path: the name of the file, with its extension. */
export const fileName = (path: string): string => path.slice(path.lastIndexOf("/") + 1);

/** What a file is, as people say it: PDF, DOCX, CSV. */
export const fileType = (path: string): string => extensionOf(path).slice(1).toUpperCase();

/** A size as people read it: 512 bytes, 14.2 kB, 3.1 MB. */
export function fileSize(bytes: number): string {
  const number = (value: number) => new Intl.NumberFormat(locale, { maximumFractionDigits: 1 }).format(value);
  if (bytes < 1000) return t("{count} bytes", { count: number(bytes) });
  return bytes < 1_000_000 ? `${number(bytes / 1000)} kB` : `${number(bytes / 1_000_000)} MB`;
}

/**
 * A file that is not an image: the wiki keeps it and gives it back, and does not open it. The
 * button saves it from the bytes that are already here, so it works for an old version too.
 */
export function FileCard({ path, content }: { path: string; content: string }) {
  const name = fileName(path);
  const [address, size] = useMemo(() => {
    const bytes = Uint8Array.from(atob(content), (letter) => letter.charCodeAt(0));
    return [URL.createObjectURL(new Blob([bytes], { type: FILE_TYPES[extensionOf(path)] ?? "application/octet-stream" })), bytes.length] as const;
  }, [path, content]);
  useEffect(() => () => URL.revokeObjectURL(address), [address]);
  return (
    <span className="file-card">
      <span className="file-mark"><Icon name="file" size={22} /></span>
      <span className="file-words"><strong>{name}</strong><span className="quiet">{fileType(path)}, {fileSize(size)}</span></span>
      <a className="button" href={address} download={name}><Icon name="download" />{t("Download")}</a>
    </span>
  );
}

/** A diagram of Mermaid as its text is written: the drawing stays while the next one is made. */
export function MermaidPreview({ title, content }: { title: string; content: string }) {
  return (
    <Guard what={title}>
      <Suspense fallback={<p className="quiet diagram-wait">{t("Loading the diagram…")}</p>}>
        <MermaidView title={title} content={content} />
      </Suspense>
    </Guard>
  );
}

export function StoryView({ path, title, content }: { path: string; title: string; content: string }) {
  // The theme of the screen: a story that changed its theme to be printed would start again.
  const theme = useScreenTheme();
  const visiting = useContext(Visiting);
  const [story, setStory] = useState<Story | null>(null);
  const [error, setError] = useState("");
  useEffect(() => {
    let current = true;
    (visiting ? get<Story>(query("/story", { path })) : post<Story>("/story", { path, content })).then(
      (answer) => { if (current) { setStory(answer); setError(""); } },
      (reason: Error) => { if (current) setError(reason.message); },
    );
    return () => { current = false; };
  }, [path, content, visiting]);
  if (error) return <p className="problem" role="alert">{error}</p>;
  if (!story) return <p className="quiet diagram-wait">{t("Building the story…")}</p>;
  if (story.state === "ready") {
    return (
      <>
        <StoryFrame title={title} address={`/render/${story.hash}?theme=${theme}`} />
        {/* A story is a frame that plays, which paper cannot do: there it is a line that says where it plays. */}
        <p className="on-paper">{t("This story plays on a screen, at {address}", { address: location.origin + pageUrl(path) })}</p>
      </>
    );
  }
  return (
    <div className="story-text">
      <p className="problem">{story.state === "refused" ? t("The story has an error, so it cannot play.") : t("The story cannot play here.")}</p>
      <pre className="source">{story.diagnostics}</pre>
    </div>
  );
}

/** The narrowest frame with room for the whole player: its stage, its outline and every control. */
const WHOLE_PLAYER = 1000;

/**
 * A column of text gets the embedded player of lonely-chart, `&embed`: the stage over one line
 * of controls. The page of the story itself, when it is wide, gets the whole one. The choice is
 * made once, since another address would start the story again.
 */
function StoryFrame({ title, address }: { title: string; address: string }) {
  const place = useRef<HTMLDivElement>(null);
  const [whole, setWhole] = useState<boolean | null>(null);
  useLayoutEffect(() => setWhole((place.current as HTMLElement).clientWidth >= WHOLE_PLAYER), []);
  return (
    <div className={whole ? "story whole" : "story"} ref={place}>
      {whole !== null && (
        <iframe title={title} src={whole ? address : `${address}&embed`} allow="fullscreen" loading="lazy"
          sandbox={whole ? "allow-scripts allow-downloads" : "allow-scripts"} />
      )}
    </div>
  );
}

class Guard extends Component<{ what: string; children: ReactNode }, { error: Error | null }> {
  override state = { error: null as Error | null };
  static getDerivedStateFromError(error: Error) {
    return { error };
  }
  override render() {
    if (!this.state.error) return this.props.children;
    return <p className="problem" role="alert">{t("{what} cannot be drawn: {error}", { what: this.props.what, error: this.state.error.message })}</p>;
  }
}
