// One way to look at a diagram of any kind: in its own page, in a page that embeds it, and in
// the comparison of two versions. Each kind loads its library only when one is on the screen.
import { IMAGE_TYPES, type Kind, extensionOf } from "@lonely-wiki/core/kinds";
import { Component, type ReactNode, Suspense, createContext, lazy, useContext, useEffect, useLayoutEffect, useRef, useState } from "react";

import { type OutgoingLink, type Story, get, post, query } from "../api.ts";
import { useTheme } from "../theme.ts";
import { t } from "../words.ts";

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
    case "page": return <pre className="source">{content}</pre>;
  }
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
  const [theme] = useTheme();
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
    return <StoryFrame title={title} address={`/render/${story.hash}?theme=${theme}`} />;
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
