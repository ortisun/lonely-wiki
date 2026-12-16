// One way to look at a diagram of any kind: in its own page, in a page that embeds it, and in
// the comparison of two versions. Each kind loads its library only when one is on the screen.
import { IMAGE_TYPES, type Kind, extensionOf } from "@lonely-wiki/core/kinds";
import { Component, type ReactNode, Suspense, lazy, useEffect, useLayoutEffect, useRef, useState } from "react";

import { type OutgoingLink, type Story, post } from "../api.ts";
import { useTheme } from "../theme.ts";

const ExcalidrawView = lazy(() => import("./excalidraw-view.tsx"));
const BpmnView = lazy(() => import("./bpmn-view.tsx"));
const DrawioView = lazy(() => import("./drawio.tsx").then((module) => ({ default: module.DrawioView })));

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
      <Suspense fallback={<p className="quiet diagram-wait">Loading the diagram…</p>}>
        <Drawn {...props} />
      </Suspense>
    </Guard>
  );
}

function Drawn({ kind, path, title, content, links }: DiagramProps) {
  switch (kind) {
    case "lonely-chart": return <StoryView title={title} content={content} />;
    case "excalidraw": return <ExcalidrawView title={title} content={content} links={links} />;
    case "bpmn": return <BpmnView title={title} content={content} links={links} />;
    case "drawio": return <DrawioView title={title} content={content} />;
    case "image": return <img className="picture" alt={title} src={`data:${IMAGE_TYPES[extensionOf(path)]};base64,${content}`} />;
    case "page": return <pre className="source">{content}</pre>;
  }
}

export function StoryView({ title, content }: { title: string; content: string }) {
  const [theme] = useTheme();
  const [story, setStory] = useState<Story | null>(null);
  const [error, setError] = useState("");
  useEffect(() => {
    let current = true;
    post<Story>("/story", { content }).then(
      (answer) => { if (current) { setStory(answer); setError(""); } },
      (reason: Error) => { if (current) setError(reason.message); },
    );
    return () => { current = false; };
  }, [content]);
  if (error) return <p className="problem" role="alert">{error}</p>;
  if (!story) return <p className="quiet diagram-wait">Building the story…</p>;
  if (story.state === "ready") {
    return <StoryFrame title={title} address={`/render/${story.hash}?theme=${theme}`} />;
  }
  return (
    <div className="story-text">
      <p className="problem">{story.state === "refused" ? "The story has an error, so it cannot play." : "The story cannot play here."}</p>
      <pre className="source">{story.diagnostics}</pre>
    </div>
  );
}

/** The narrowest size at which the player of lonely-chart shows its stage beside its outline. */
const PLAYER = { width: 1040, height: 700 };

/**
 * The player leaves no room for the stage in a frame as narrow as a column of text. There the
 * frame keeps the size the player needs and is drawn smaller; on a phone it is tall instead.
 */
function StoryFrame({ title, address }: { title: string; address: string }) {
  const place = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(0);
  useLayoutEffect(() => {
    const observer = new ResizeObserver(([entry]) => setWidth(Math.floor(entry?.contentRect.width ?? 0)));
    observer.observe(place.current as HTMLElement);
    return () => observer.disconnect();
  }, []);
  const scaled = width >= 560 && width < PLAYER.width;
  const size = scaled ? PLAYER : { width, height: width < 560 ? 860 : Math.min(780, Math.round(width * 0.64)) };
  const scale = scaled ? width / PLAYER.width : 1;
  return (
    <div className="story" ref={place} style={{ height: width ? size.height * scale : 420 }}>
      {width > 0 && (
        <iframe title={title} src={address} sandbox="allow-scripts allow-downloads" allow="fullscreen" loading="lazy"
          style={{ width: size.width, height: size.height, transform: `scale(${scale})` }} />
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
    return <p className="problem" role="alert">{this.props.what} cannot be drawn: {this.state.error.message}</p>;
  }
}
