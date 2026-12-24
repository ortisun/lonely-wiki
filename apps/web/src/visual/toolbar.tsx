// The toolbar above the text of a page, for whoever knows no Markdown. It writes Markdown all
// the same, in both modes of the editor, with the commands of `commands.ts`. It is one stop of
// the Tab key: the arrows move inside it, and Escape returns to the text.
import type { EditorState, TransactionSpec } from "@codemirror/state";
import type { EditorView } from "@codemirror/view";
import { type KeyboardEvent, useCallback, useEffect, useRef, useState, useSyncExternalStore } from "react";

import type { DocumentEntry } from "../api.ts";
import { Icon, type IconName } from "../icons.tsx";
import { t } from "../words.ts";
import { type Formats, type Level, type LinkFound, formatsAt, insertRule, insertTable, linkAt, setHeading, toggleBlock, toggleCode, toggleInline } from "./commands.ts";
import type { PageHandle, Watched } from "./handle.ts";
import { KEYS, ariaKeys, shownKeys } from "./keys.ts";
import { LinkPanel } from "./link-panel.tsx";
import { answer, watch } from "./live.ts";

const NONE: Formats = { bold: false, italic: false, strike: false, code: false, link: false, heading: 0, bullets: false, numbers: false, tasks: false, quote: false, plain: false };

interface Tool {
  id: string;
  icon: IconName;
  name: string;
  keys?: string;
  /** Starts a group of buttons, with a little room before it. */
  first?: boolean;
  on?: (formats: Formats) => boolean;
  /** Works inside a block of code too, where nothing else does. */
  always?: boolean;
  run: (state: EditorState) => TransactionSpec | null;
}

const BEFORE: readonly Tool[] = [
  { id: "bold", icon: "bold", name: t("Bold"), keys: KEYS.bold, on: (formats) => formats.bold, run: (state) => toggleInline(state, "bold") },
  { id: "italic", icon: "italic", name: t("Italic"), keys: KEYS.italic, on: (formats) => formats.italic, run: (state) => toggleInline(state, "italic") },
  { id: "strike", icon: "strike", name: t("Strikethrough"), keys: KEYS.strike, on: (formats) => formats.strike, run: (state) => toggleInline(state, "strike") },
];
const AFTER: readonly Tool[] = [
  { id: "bullets", icon: "bullets", name: t("Bullet list"), keys: KEYS.bullets, first: true, on: (formats) => formats.bullets, run: (state) => toggleBlock(state, "bullets") },
  { id: "numbers", icon: "numbers", name: t("Numbered list"), keys: KEYS.numbers, on: (formats) => formats.numbers, run: (state) => toggleBlock(state, "numbers") },
  { id: "tasks", icon: "task", name: t("Task list"), keys: KEYS.tasks, on: (formats) => formats.tasks, run: (state) => toggleBlock(state, "tasks") },
  { id: "quote", icon: "quote", name: t("Quotation"), keys: KEYS.quote, first: true, on: (formats) => formats.quote, run: (state) => toggleBlock(state, "quote") },
  { id: "code", icon: "code", name: t("Code"), keys: KEYS.code, always: true, on: (formats) => formats.code, run: toggleCode },
];
const LAST: readonly Tool[] = [
  { id: "table", icon: "table", name: t("Table"), first: true, run: (state) => insertTable(state, [t("Column 1"), t("Column 2")]) },
  { id: "rule", icon: "rule", name: t("Horizontal rule"), run: insertRule },
];

const LEVELS: readonly { level: Level; name: string; keys: string }[] = [
  { level: 0, name: t("Text"), keys: KEYS.text }, { level: 1, name: t("Heading 1"), keys: KEYS.heading1 },
  { level: 2, name: t("Heading 2"), keys: KEYS.heading2 }, { level: 3, name: t("Heading 3"), keys: KEYS.heading3 },
];

/** The formats at the caret of an editor, read again whenever its text or its caret changes. */
function useFormats(view: EditorView | null): Formats {
  const last = useRef<{ key: string; formats: Formats }>({ key: "", formats: NONE });
  const listen = useCallback((tell: () => void) => (view ? watch(view, tell) : () => undefined), [view]);
  return useSyncExternalStore(listen, () => {
    if (!view) return NONE;
    const formats = formatsAt(view.state);
    const key = JSON.stringify(formats);
    if (key !== last.current.key) last.current = { key, formats };
    return last.current.formats;
  });
}

const withKeys = (name: string, keys?: string): string => (keys ? `${name} (${shownKeys(keys)})` : name);

export default function FormatBar({ text, documents }: { text: Watched<PageHandle>; documents: readonly DocumentEntry[] }) {
  const view = useSyncExternalStore(text.subscribe, () => text.current?.view ?? null);
  const formats = useFormats(view);
  const bar = useRef<HTMLDivElement>(null);
  // The one button that the Tab key stops at: the last one the arrows left.
  const [stop, setStop] = useState("bold");
  const [menu, setMenu] = useState(false);
  const [link, setLink] = useState<LinkFound | { words: string } | null>(null);
  const items = (): HTMLElement[] => [...(bar.current?.querySelectorAll<HTMLElement>(":scope > [data-tool], :scope > .format-menu > [data-tool]") ?? [])];

  const openLink = useCallback(() => {
    if (!view || formatsAt(view.state).plain) return;
    const { from, to } = view.state.selection.main;
    // Words of one line only: a link does not run over two paragraphs.
    setLink(linkAt(view.state) ?? { words: view.state.sliceDoc(from, Math.min(to, view.state.doc.lineAt(from).to)) });
  }, [view]);
  // The keys of the editor that belong to the toolbar: the one of a link, and the one that comes here.
  useEffect(() => (view ? answer(view, (what) => (what === "link" ? openLink() : (items().find((one) => one.dataset.tool === stop) ?? items()[0])?.focus())) : undefined), [view, openLink, stop]);
  // A click outside the menu of the headings closes it.
  useEffect(() => {
    if (!menu) return undefined;
    const away = (event: MouseEvent) => { if (!(event.target as Element).closest(".format-menu")) setMenu(false); };
    document.addEventListener("mousedown", away);
    return () => document.removeEventListener("mousedown", away);
  }, [menu]);

  const run = (command: (state: EditorState) => TransactionSpec | null) => {
    if (!view) return;
    const spec = command(view.state);
    if (spec) view.dispatch(spec);
    view.focus();
  };
  const keys = (event: KeyboardEvent<HTMLDivElement>) => {
    const all = items();
    const at = all.indexOf(document.activeElement as HTMLElement);
    if (at < 0) return;
    const to = event.key === "ArrowRight" ? (at + 1) % all.length : event.key === "ArrowLeft" ? (at + all.length - 1) % all.length
      : event.key === "Home" ? 0 : event.key === "End" ? all.length - 1 : -1;
    if (to >= 0) {
      event.preventDefault();
      all[to]?.focus();
    } else if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      view?.focus();
    }
  };
  const button = (tool: Tool) => {
    // Until the editor arrives there is nothing to format.
    const off = !view || (formats.plain && !tool.always);
    return (
      <button key={tool.id} type="button" data-tool={tool.id} className={tool.first ? "first" : undefined} tabIndex={stop === tool.id ? 0 : -1}
        aria-label={tool.name} title={withKeys(tool.name, tool.keys)} aria-keyshortcuts={tool.keys ? ariaKeys(tool.keys) : undefined}
        aria-pressed={tool.on ? tool.on(formats) : undefined} aria-disabled={off || undefined}
        onClick={() => { if (!off) run(tool.run); }}>
        <Icon name={tool.icon} />
      </button>
    );
  };
  const plain = !view || formats.plain;
  const level = LEVELS.find((one) => one.level === formats.heading);
  const levelName = level?.name ?? t("Heading {level}", { level: formats.heading });
  const menuKeys = (event: KeyboardEvent<HTMLDivElement>) => {
    const all = [...event.currentTarget.querySelectorAll<HTMLElement>("[role=menuitemradio]")];
    const at = all.indexOf(document.activeElement as HTMLElement);
    const to = event.key === "ArrowDown" ? (at + 1) % all.length : event.key === "ArrowUp" ? (at + all.length - 1) % all.length
      : event.key === "Home" ? 0 : event.key === "End" ? all.length - 1 : -1;
    if (to >= 0) {
      event.preventDefault();
      all[to]?.focus();
    } else if (event.key === "Escape" || event.key === "Tab") {
      // Escape closes the menu and stays on its button. It is not the Escape that leaves the toolbar.
      if (event.key === "Escape") event.preventDefault();
      setMenu(false);
      items().find((one) => one.dataset.tool === "heading")?.focus();
    }
    if (event.key !== "Tab") event.stopPropagation();
  };
  return (
    // The pointer does not take the focus from the text: the selection stays where the format goes.
    <div className="format-bar" ref={bar} role="toolbar" aria-label={t("Format the text")} aria-orientation="horizontal"
      onKeyDown={keys} onMouseDown={(event) => { if (!(event.target as Element).closest(".link-panel")) event.preventDefault(); }}
      onFocus={(event) => { const tool = (event.target as HTMLElement).dataset.tool; if (tool) setStop(tool); }}>
      {BEFORE.map(button)}
      <div className="format-menu first">
        <button type="button" data-tool="heading" tabIndex={stop === "heading" ? 0 : -1} aria-haspopup="menu" aria-expanded={menu}
          aria-label={t("Text or heading: {name}", { name: levelName })} title={t("Text or heading")} aria-disabled={plain || undefined}
          onClick={() => { if (!plain) setMenu(!menu); }}
          onKeyDown={(event) => { if (event.key === "ArrowDown" && !plain) { event.preventDefault(); setMenu(true); } }}>
          <Icon name="heading" /><span>{levelName}</span><Icon name="chevron" size={12} />
        </button>
        {menu && (
          <div role="menu" aria-label={t("Text or heading")} onKeyDown={menuKeys}
            ref={(made) => { if (made && !made.contains(document.activeElement)) (made.querySelector<HTMLElement>("[aria-checked=true]") ?? made.querySelector<HTMLElement>("button"))?.focus(); }}>
            {LEVELS.map((one) => (
              <button key={one.level} type="button" role="menuitemradio" aria-checked={one.level === formats.heading} tabIndex={-1} aria-keyshortcuts={ariaKeys(one.keys)}
                className={`level-${one.level}`} onClick={() => { setMenu(false); run((state) => setHeading(state, one.level)); }}>
                <span className="checked">{one.level === formats.heading && <Icon name="check" size={14} />}</span>
                <span className="level-name">{one.name}</span><kbd>{shownKeys(one.keys)}</kbd>
              </button>
            ))}
          </div>
        )}
      </div>
      {AFTER.map(button)}
      <button type="button" data-tool="link" tabIndex={stop === "link" ? 0 : -1} aria-label={t("Link")} title={withKeys(t("Link"), KEYS.link)}
        aria-keyshortcuts={ariaKeys(KEYS.link)} aria-pressed={formats.link} aria-expanded={link !== null} aria-disabled={plain || undefined}
        onClick={() => (link ? setLink(null) : openLink())}>
        <Icon name="link" />
      </button>
      {LAST.map(button)}
      {link && view && <LinkPanel key={"from" in link ? link.from : -1} view={view} documents={documents} found={link} onClose={() => setLink(null)} />}
    </div>
  );
}
