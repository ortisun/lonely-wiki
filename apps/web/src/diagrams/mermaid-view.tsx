// Mermaid draws its diagrams in the browser. What it returns carries no script and no HTML of
// the author: a label is text, and a link that is not a web address or a path is left out.
import mermaid from "mermaid";
import { useEffect, useId, useRef, useState } from "react";

import { useTheme } from "../theme.ts";
import { t } from "../words.ts";

type Drawn = { svg: string } | { problem: string };

/** A screen reader gets the name of the document when the diagram gives none of its own. */
function named(svg: string, title: string): string {
  const end = svg.indexOf(">");
  if (/\saria-label(ledby)?=/.test(svg.slice(0, end))) return svg;
  const name = title.replace(/&/g, "&amp;").replace(/"/g, "&quot;").replace(/</g, "&lt;");
  return svg.replace("<svg ", `<svg aria-label="${name}" `);
}

export default function MermaidView({ title, content }: { title: string; content: string }) {
  const [theme] = useTheme();
  // Two drawings of the same text can be on one screen, a page and its editor, so each has its own ids.
  const id = `mermaid-${useId().replace(/[^a-zA-Z0-9]/g, "")}`;
  const [drawn, setDrawn] = useState<Drawn | null>(null);
  const place = useRef<HTMLDivElement>(null);
  useEffect(() => {
    let current = true;
    // Mermaid lays the diagram out for the room it has, which reads better than a wide one made small.
    const room = (place.current?.clientWidth ?? 0) - 32;
    mermaid.render(id, content, { config: { theme: theme === "dark" ? "dark" : "default" }, ...(room > 200 ? { availableWidth: room } : {}) }).then(
      ({ svg }) => { if (current) setDrawn({ svg: named(svg, title) }); },
      (error: Error) => { if (current) setDrawn({ problem: error.message }); },
    );
    return () => { current = false; };
  }, [id, content, theme, title]);
  return (
    <div ref={place} className="mermaid-place">
      {!drawn ? <p className="quiet diagram-wait">{t("Drawing the diagram…")}</p>
        : "problem" in drawn ? (
          <div className="story-text">
            <p className="problem">{t("The diagram has an error, so it cannot be drawn.")}</p>
            <pre className="source">{drawn.problem}</pre>
          </div>
        ) : <div className="mermaid-drawing" dangerouslySetInnerHTML={{ __html: drawn.svg }} />}
    </div>
  );
}
