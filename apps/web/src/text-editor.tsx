import { type CompletionContext, autocompletion } from "@codemirror/autocomplete";
import { markdown } from "@codemirror/lang-markdown";
import { Prec } from "@codemirror/state";
import { EditorView, keymap } from "@codemirror/view";
import { basicSetup } from "codemirror";
import { useEffect, useRef } from "react";
import { yCollab, yUndoManagerKeymap } from "y-codemirror.next";

import type { DocumentEntry } from "./api.ts";
import { kindName } from "./kind-names.ts";
import type { Binding } from "./together.ts";
import { type Figures, type PageHandle, pageEditing, pageGrammar, showVisual } from "./visual/live.ts";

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

export default function TextEditor({ content, label, plain, documents, handle, together, visual = false, figures, onChange, onFiles }: {
  content: string; label: string; plain: boolean; documents: readonly DocumentEntry[];
  /** The text that several people write. With it the editor shows that text and not `content`, with the cursor of each person, and undoes only one's own words. */
  together?: Binding | undefined;
  /** A page reads as it will be drawn, over the same text. Otherwise the text is shown as it is written. */
  visual?: boolean;
  /** Finds what an embed of the page shows, for the visual mode. */
  figures?: Figures | undefined;
  /** Filled while the editor lives, for a button outside it to write where the cursor is. */
  handle?: { current: PageHandle | null };
  onChange: (text: string) => void;
  /** Called with the files that the person pasted or dropped in the text, after the cursor went where they fell. */
  onFiles?: ((files: File[]) => void) | undefined;
}) {
  const place = useRef<HTMLDivElement>(null);
  const report = useRef(onChange);
  report.current = onChange;
  const figure = useRef(figures);
  figure.current = figures;
  const editor = useRef<EditorView | null>(null);
  const known = useRef(documents);
  known.current = documents;
  const files = useRef(onFiles);
  files.current = onFiles;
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
      doc: together ? together.text.toString() : content, parent: place.current as HTMLElement,
      extensions: [
        basicSetup, look, EditorView.lineWrapping, EditorView.contentAttributes.of({ "aria-label": label, spellcheck: plain ? "false" : "true" }),
        ...(plain ? [] : [markdown({ extensions: pageGrammar }), pageEditing(visual, (target) => figure.current?.(target) ?? null)]), autocompletion({ override: [complete] }),
        EditorView.updateListener.of((update) => { if (update.docChanged) report.current(update.state.doc.toString()); }),
        ...(together ? [Prec.high(keymap.of(yUndoManagerKeymap)), yCollab(together.text, together.awareness, { undoManager: together.undo })] : []),
        EditorView.domEventHandlers({
          // A copy from a text editor brings its words and a picture of them: the words are what was meant.
          paste(event) {
            const pasted = [...(event.clipboardData?.files ?? [])];
            if (!files.current || !pasted.length || event.clipboardData?.getData("text/plain")) return false;
            event.preventDefault();
            files.current(pasted);
            return true;
          },
          drop(event, editor) {
            const dropped = [...(event.dataTransfer?.files ?? [])];
            if (!files.current || !dropped.length) return false;
            event.preventDefault();
            const at = editor.posAtCoords({ x: event.clientX, y: event.clientY });
            if (at !== null) editor.dispatch({ selection: { anchor: at } });
            files.current(dropped);
            return true;
          },
        }),
      ],
    });
    view.focus();
    editor.current = view;
    if (handle) {
      handle.current = {
        view,
        insert: (text) => {
          const all = view.state.doc.toString();
          // A cursor that never left the start says nothing about where: the end of the page is the safe place.
          let at = view.state.selection.main.from || all.length;
          // The properties at the top of a page are not text, and an embed inside them would break them.
          const properties = /^---\n[\s\S]*?\n---[ \t]*(?:\n|$)/.exec(all);
          if (properties && at < properties[0].length) at = properties[0].length;
          // On lines of its own, so that it is a figure and not a word of the paragraph around it.
          const [before, after] = [all.slice(0, at), all.slice(at)];
          const lead = before === "" || before.endsWith("\n\n") ? "" : before.endsWith("\n") ? "\n" : "\n\n";
          const trail = after === "" || after.startsWith("\n") ? "\n" : "\n\n";
          view.dispatch({ changes: { from: at, insert: lead + text + trail }, selection: { anchor: at + lead.length + text.length + 1 }, scrollIntoView: true });
          view.focus();
        },
      };
    }
    return () => {
      if (handle) handle.current = null;
      view.destroy();
    };
  }, []);
  // The mode changes inside the same editor, so the text, the caret and the history of undo stay.
  useEffect(() => {
    if (editor.current && !plain) showVisual(editor.current, visual);
  }, [visual, figures, plain]);
  return <div className="text-editor" ref={place} />;
}
