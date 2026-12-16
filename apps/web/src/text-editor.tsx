import { type CompletionContext, autocompletion } from "@codemirror/autocomplete";
import { markdown } from "@codemirror/lang-markdown";
import { EditorView } from "@codemirror/view";
import { basicSetup } from "codemirror";
import { useEffect, useRef } from "react";

import type { DocumentEntry } from "./api.ts";
import { kindName } from "./kind-names.ts";

const look = EditorView.theme({
  "&": { height: "100%", fontSize: "14px", backgroundColor: "var(--panel)", color: "var(--text)" },
  ".cm-scroller": { fontFamily: "var(--mono)", lineHeight: "1.6" },
  ".cm-content": { caretColor: "var(--text)", padding: "16px 0" },
  ".cm-cursor": { borderLeftColor: "var(--text)" },
  ".cm-gutters": { backgroundColor: "var(--panel)", color: "var(--muted)", border: "none" },
  ".cm-activeLine, .cm-activeLineGutter": { backgroundColor: "var(--hover)" },
  "&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground, .cm-selectionBackground": { backgroundColor: "var(--selected) !important" },
  ".cm-tooltip": { backgroundColor: "var(--floating)", color: "var(--text)", border: "1px solid var(--border)" },
  ".cm-tooltip-autocomplete ul li[aria-selected]": { backgroundColor: "var(--accent)", color: "var(--on-accent)" },
});

export default function TextEditor({ content, label, plain, documents, onChange }: {
  content: string; label: string; plain: boolean; documents: readonly DocumentEntry[]; onChange: (text: string) => void;
}) {
  const place = useRef<HTMLDivElement>(null);
  const report = useRef(onChange);
  report.current = onChange;
  const known = useRef(documents);
  known.current = documents;
  useEffect(() => {
    // After `[[`, offer every document; an embed and a diagram keep the whole path.
    const complete = (context: CompletionContext) => {
      const before = context.matchBefore(/\[\[[^[\]|#\n]*/);
      if (!before) return null;
      const names = new Map<string, number>();
      for (const { title } of known.current) names.set(title.toLowerCase(), (names.get(title.toLowerCase()) ?? 0) + 1);
      return {
        from: before.from + 2,
        options: known.current.map(({ path, title, kind }) => {
          const target = kind === "page" && names.get(title.toLowerCase()) === 1 ? title : path;
          return {
            label: title, detail: `${path}, ${kindName(kind)}`,
            apply: (view: EditorView, _completion: unknown, from: number, to: number) => {
              const closed = view.state.sliceDoc(to, to + 2) === "]]";
              const insert = closed ? target : `${target}]]`;
              view.dispatch({ changes: { from, to, insert }, selection: { anchor: from + target.length + 2 } });
            },
          };
        }),
      };
    };
    const view = new EditorView({
      doc: content, parent: place.current as HTMLElement,
      extensions: [
        basicSetup, look, EditorView.lineWrapping, EditorView.contentAttributes.of({ "aria-label": label, spellcheck: plain ? "false" : "true" }),
        ...(plain ? [] : [markdown()]), autocompletion({ override: [complete] }),
        EditorView.updateListener.of((update) => { if (update.docChanged) report.current(update.state.doc.toString()); }),
      ],
    });
    view.focus();
    return () => view.destroy();
  }, []);
  return <div className="text-editor" ref={place} />;
}
