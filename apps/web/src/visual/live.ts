// The visual mode of the editor of a page. The text stays the same Markdown, in the same
// editor: this module only decorates it, from the pieces that `pieces.ts` finds. Switching the
// mode reconfigures one compartment, so the text, the caret and the history of undo stay.
import { HighlightStyle, syntaxHighlighting, syntaxTree } from "@codemirror/language";
import { Compartment, type Extension, Facet, Prec, type Range, StateEffect, StateField } from "@codemirror/state";
import { Decoration, type DecorationSet, EditorView, WidgetType, keymap, placeholder } from "@codemirror/view";
import type { Kind } from "@lonely-wiki/core/kinds";

import { kindName } from "../kind-names.ts";
import { t } from "../words.ts";
import { diagramBox, diagramFigures, diagramHeld, diagramLines, diagramsOfPage, offerChanged } from "./diagrams.ts";
import { type Level, formatsAt, setHeading, toggleBlock, toggleCode, toggleInline, toggleTask, toggleTaskAt } from "./commands.ts";
import { KEYS, shownKeys } from "./keys.ts";
import { type Drawn, type Figure, type Figures, type Run, type TableModel, pieces } from "./pieces.ts";

export type { PageHandle } from "./handle.ts";
export { pageGrammar } from "./marks.ts";
export type { Figures } from "./pieces.ts";

type Katex = typeof import("katex").default;

// KaTeX is asked for at the first formula, and every formula that waited is drawn when it arrives.
let katex: Katex | null = null;
let asked: Promise<void> | null = null;
const withKatex = (): Promise<void> => (asked ??= import("katex").then((module) => { katex = module.default; }));

/** Draw a formula with the options of the server, so that the editor shows what the page will. */
function formula(holder: HTMLElement, source: string, display: boolean, view: EditorView): void {
  const draw = (): void => katex?.render(source, holder, { throwOnError: false, trust: false, strict: "ignore", maxExpand: 500, maxSize: 20, displayMode: display });
  if (katex) return draw();
  holder.textContent = source;
  void withKatex().then(() => {
    if (!holder.isConnected) return;
    draw();
    view.requestMeasure();
  });
}

class Check extends WidgetType {
  readonly done: boolean;
  constructor(done: boolean) {
    super();
    this.done = done;
  }
  override eq(other: Check): boolean { return other.done === this.done; }
  toDOM(view: EditorView): HTMLElement {
    const box = document.createElement("input");
    box.type = "checkbox";
    box.className = "cm-v-check";
    box.checked = this.done;
    // The keyboard checks a task from its line, so the boxes are not stops of the Tab key.
    box.tabIndex = -1;
    box.setAttribute("aria-label", this.done ? t("Done") : t("To do"));
    box.title = t("{keys} checks or clears the task of the line", { keys: shownKeys(KEYS.check) });
    box.addEventListener("mousedown", (event) => event.preventDefault());
    box.addEventListener("click", (event) => {
      event.preventDefault();
      const spec = toggleTaskAt(view.state, view.posAtDOM(box));
      if (spec) view.dispatch(spec);
    });
    return box;
  }
}

class Rule extends WidgetType {
  override eq(): boolean { return true; }
  toDOM(): HTMLElement {
    const rule = document.createElement("span");
    rule.className = "cm-v-rule";
    return rule;
  }
  override ignoreEvent(): boolean { return false; }
}

class Formula extends WidgetType {
  readonly source: string;
  readonly display: boolean;
  readonly block: boolean;
  constructor(source: string, display: boolean, block: boolean) {
    super();
    [this.source, this.display, this.block] = [source, display, block];
  }
  override eq(other: Formula): boolean { return other.source === this.source && other.display === this.display && other.block === this.block; }
  toDOM(view: EditorView): HTMLElement {
    const holder = document.createElement(this.block ? "div" : "span");
    holder.className = this.block ? "cm-v-formula cm-v-formula-block" : "cm-v-formula";
    formula(holder, this.source, this.display, view);
    return holder;
  }
  override ignoreEvent(): boolean { return false; }
}

const RUNS: readonly (readonly [keyof Run, string])[] = [["strong", "strong"], ["em", "em"], ["strike", "s"], ["code", "code"]];

function cell(tag: "th" | "td", at: number, runs: readonly Run[], align: string | null, view: EditorView): HTMLElement {
  const made = document.createElement(tag);
  made.dataset.at = String(at);
  if (align) made.style.textAlign = align;
  for (const run of runs) {
    let inner: HTMLElement = document.createElement("span");
    if (run.formula) formula(inner, run.text, false, view);
    else inner.textContent = run.text;
    if (run.link) inner.className = "cm-v-link";
    for (const [name, element] of RUNS) {
      if (!run[name]) continue;
      const outer = document.createElement(element);
      outer.append(inner);
      inner = outer;
    }
    made.append(inner);
  }
  return made;
}

class TableBox extends WidgetType {
  readonly table: TableModel;
  readonly key: string;
  constructor(table: TableModel) {
    super();
    this.table = table;
    this.key = JSON.stringify(table);
  }
  override eq(other: TableBox): boolean { return other.key === this.key; }
  toDOM(view: EditorView): HTMLElement {
    const { head, rows, align } = this.table;
    const box = document.createElement("div");
    box.className = "cm-v-table prose";
    const table = box.appendChild(document.createElement("table"));
    const top = table.appendChild(document.createElement("thead")).appendChild(document.createElement("tr"));
    head.forEach((one, index) => top.append(cell("th", one.at, one.runs, align[index] ?? null, view)));
    const body = table.appendChild(document.createElement("tbody"));
    for (const row of rows) {
      const line = body.appendChild(document.createElement("tr"));
      // A row has as many cells as the header: what is missing is empty, and what is over is left out.
      head.forEach((_, index) => line.append(cell("td", row[index]?.at ?? row[row.length - 1]?.at ?? 0, row[index]?.runs ?? [], align[index] ?? null, view)));
    }
    // A click on a cell puts the caret in that cell of the source, which then shows.
    box.addEventListener("mousedown", (event) => {
      const at = (event.target as Element).closest<HTMLElement>("[data-at]")?.dataset.at;
      if (at === undefined) return;
      event.preventDefault();
      view.dispatch({ selection: { anchor: view.posAtDOM(box) + Number(at) }, scrollIntoView: true });
      view.focus();
    });
    return box;
  }
}

/** A circle for a page and a square for anything else, as everywhere a kind is shown. */
function kindMark(kind: Kind): SVGElement {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("class", `kind-mark ${kind === "page" ? "of-page" : "of-diagram"}`);
  for (const [name, value] of [["width", "10"], ["height", "10"], ["viewBox", "0 0 10 10"], ["aria-hidden", "true"]] as const) svg.setAttribute(name, value);
  const shape = svg.appendChild(document.createElementNS("http://www.w3.org/2000/svg", kind === "page" ? "circle" : "rect"));
  const size: readonly (readonly [string, string])[] = kind === "page" ? [["cx", "5"], ["cy", "5"], ["r", "3.25"]] : [["x", "1.5"], ["y", "1.5"], ["width", "7"], ["height", "7"]];
  for (const [name, value] of size) shape.setAttribute(name, value);
  return svg;
}

class FigureBox extends WidgetType {
  readonly target: string;
  readonly figure: Figure | null;
  constructor(target: string, figure: Figure | null) {
    super();
    [this.target, this.figure] = [target, figure];
  }
  override eq(other: FigureBox): boolean {
    const [mine, theirs] = [this.figure, other.figure];
    return other.target === this.target && mine?.path === theirs?.path && mine?.src === theirs?.src && mine?.title === theirs?.title && mine?.kind === theirs?.kind;
  }
  toDOM(view: EditorView): HTMLElement {
    const box = document.createElement("span");
    box.className = "cm-v-figure";
    const { figure } = this;
    if (figure?.src) {
      const image = box.appendChild(document.createElement("img"));
      image.className = "picture";
      image.alt = figure.title;
      image.draggable = false;
      // The picture has its height only when it arrives, and the editor has to measure its lines again.
      image.addEventListener("load", () => view.requestMeasure());
      image.addEventListener("error", () => view.requestMeasure());
      image.src = figure.src;
      return box;
    }
    const card = box.appendChild(document.createElement("span"));
    card.className = "cm-v-card";
    if (figure) card.append(kindMark(figure.kind));
    const title = card.appendChild(document.createElement("span"));
    title.className = "cm-v-card-title";
    title.textContent = figure?.title ?? this.target;
    const what = card.appendChild(document.createElement("span"));
    what.className = "quiet";
    what.textContent = figure ? kindName(figure.kind) : t("No document has this name yet");
    return box;
  }
  override ignoreEvent(): boolean { return false; }
}

function widgetOf(state: EditorView["state"], drawn: Drawn, block: boolean): WidgetType {
  if (drawn.type === "check") return new Check(drawn.done);
  if (drawn.type === "rule") return new Rule();
  if (drawn.type === "formula") return new Formula(drawn.source, drawn.display, block);
  if (drawn.type === "table") return new TableBox(drawn.table);
  if (drawn.type === "diagram") return diagramBox(state, drawn.kind, drawn.content);
  return new FigureBox(drawn.target, drawn.figure);
}

const hidden = Decoration.replace({});
const words = new Map<string, Decoration>();
const wordsOf = (name: string): Decoration => {
  const known = words.get(name) ?? Decoration.mark({ class: `cm-v-${name}` });
  words.set(name, known);
  return known;
};

/** The room that an item of a list leaves before its words: wider for a task, whose box stands there. */
const roomOf = (depth: number, task: boolean): string => `${task ? (depth - 1) * 1.75 + 2.3 : depth * 1.75}em`;

function decorate(state: EditorView["state"], figures: Figures): DecorationSet {
  const ranges: Range<Decoration>[] = [];
  for (const piece of pieces(state, figures)) {
    if (piece.kind === "hide") ranges.push(hidden.range(piece.from, piece.to));
    else if (piece.kind === "mark") ranges.push(wordsOf(piece.name).range(piece.from, piece.to));
    else if (piece.kind === "line") {
      const names = piece.name.split(" ");
      ranges.push(Decoration.line({
        class: names.map((name) => `cm-v-${name}`).join(" "),
        ...(piece.depth ? { attributes: { style: `--v-list: ${roomOf(piece.depth, names.includes("task"))}` } } : {}),
      }).range(piece.from));
    } else if (piece.kind === "widget") ranges.push(Decoration.replace({ widget: widgetOf(state, piece.widget, piece.block), block: piece.block }).range(piece.from, piece.to));
    else ranges.push(Decoration.widget({ widget: widgetOf(state, piece.widget, false), side: 1 }).range(piece.from));
  }
  return Decoration.set(ranges, true);
}

/** Asks the visual mode to draw again when something outside the text changed, such as a file that waits to be saved. */
const redraw = StateEffect.define<null>();

const drawing = (figures: Figures): Extension => StateField.define<DecorationSet>({
  create: (state) => decorate(state, figures),
  update(value, transaction) {
    const again = transaction.docChanged || transaction.selection !== undefined || transaction.effects.some((effect) => effect.is(redraw)) || offerChanged(transaction.effects)
      || syntaxTree(transaction.startState) !== syntaxTree(transaction.state);
    return again ? decorate(transaction.state, figures) : value;
  },
  provide: (field) => EditorView.decorations.from(field),
});

// Whole pixels for the height of a line of code, so that no seam shows between the grounds of two lines.
const mono = { fontFamily: "var(--mono)", fontSize: "14px", lineHeight: "22px" };
const ground = { ...mono, backgroundColor: "var(--side)", padding: "0 18px", textIndent: "0" };

// The look of a page: its font, its measure and its sizes, as `.prose` has them in styles.css.
const pageLook = EditorView.theme({
  "&": { fontSize: "16.5px" },
  // The heights of the lines are whole pixels, so that the grounds of two lines of code meet without a seam.
  ".cm-scroller": { fontFamily: "var(--sans)", lineHeight: "28px" },
  ".cm-gutters": { display: "none" },
  ".cm-content": { maxWidth: "784px", margin: "0 auto", padding: "28px 32px 96px" },
  // An item of a list hangs: its mark stands in the room at the left, and every line of its words starts at the same place.
  ".cm-line": { padding: "0 0 0 calc(var(--v-bar, 0px) + var(--v-list, 0px))", textIndent: "calc(0px - var(--v-list, 0px))" },
  ".cm-activeLine": { backgroundColor: "transparent" },
  ".cm-placeholder": { color: "var(--muted)" },
  ".cm-line.cm-v-h1": { fontSize: "30px", fontWeight: "600", lineHeight: "38px", letterSpacing: "-0.018em", paddingBottom: "4px" },
  ".cm-line.cm-v-h2": { fontSize: "23px", fontWeight: "600", lineHeight: "30px", letterSpacing: "-0.01em", paddingTop: "10px", paddingBottom: "2px" },
  ".cm-line.cm-v-h3": { fontSize: "19px", fontWeight: "600", lineHeight: "26px", paddingTop: "6px" },
  ".cm-line.cm-v-h4, .cm-line.cm-v-h5, .cm-line.cm-v-h6": { fontWeight: "600" },
  ".cm-line.cm-v-quote": { "--v-bar": "20px", boxShadow: "inset 2px 0 0 var(--border)", color: "var(--muted)" },
  ".cm-line.cm-v-code": ground,
  ".cm-line.cm-v-front": { ...ground, fontSize: "13px", lineHeight: "20px", color: "var(--muted)" },
  // The text often starts on the line right after the properties: a clear border keeps the two apart.
  ".cm-line.cm-v-front.cm-v-last": { borderBottom: "12px solid transparent", backgroundClip: "padding-box", borderRadius: "0 0 8px 8px / 0 0 20px 20px" },
  // One pixel of the same ground under each line covers the seam that a line of a fraction of a pixel would leave.
  ".cm-line.cm-v-code:not(.cm-v-last, .cm-v-quote), .cm-line.cm-v-front:not(.cm-v-last)": { boxShadow: "0 1px 0 var(--side)" },
  ".cm-line.cm-v-first": { paddingTop: "12px", borderRadius: "8px 8px 0 0" },
  ".cm-line.cm-v-last": { paddingBottom: "12px", borderRadius: "0 0 8px 8px" },
  ".cm-line.cm-v-first.cm-v-last": { borderRadius: "8px" },
  ".cm-line.cm-v-source": mono,
  ".cm-v-source": { fontFamily: "var(--mono)", fontSize: "0.875em" },
  ".cm-v-fence, .cm-v-quiet": { color: "var(--muted)" },
  ".cm-v-strong": { fontWeight: "700" },
  ".cm-v-em": { fontStyle: "italic" },
  ".cm-v-strike": { textDecoration: "line-through" },
  "span.cm-v-code": { fontFamily: "var(--mono)", fontSize: "0.875em", backgroundColor: "var(--hover)", padding: "0.1em 0.35em", borderRadius: "4px" },
  // The editor draws the selection behind the text, where a ground would cover it. On a ground, the browser draws it.
  ".cm-line.cm-v-code ::selection, .cm-line.cm-v-code::selection, .cm-line.cm-v-front ::selection, .cm-line.cm-v-front::selection, .cm-line span.cm-v-code::selection, .cm-line span.cm-v-code ::selection":
    { backgroundColor: "var(--selected) !important" },
  ".cm-v-link": { color: "var(--accent)", textDecoration: "underline", textUnderlineOffset: "0.18em", textDecorationThickness: "1px" },
  ".cm-v-prefix": { display: "inline-block", minWidth: "var(--v-list)", textIndent: "0", textAlign: "right", whiteSpace: "pre" },
  // The mark of a bullet stays a character of the text, and a dot is drawn over it.
  ".cm-v-bullet, .cm-v-nobullet": { position: "relative", color: "transparent" },
  ".cm-v-bullet::before": { content: '"•"', position: "absolute", left: "0", right: "0", textAlign: "center", color: "var(--text)" },
  ".cm-v-quote .cm-v-bullet::before": { color: "var(--muted)" },
  ".cm-v-number": { fontVariantNumeric: "tabular-nums" },
  ".cm-v-check": { width: "15px", height: "15px", margin: "0", verticalAlign: "-2px", accentColor: "var(--accent)", cursor: "pointer" },
  ".cm-v-rule": { display: "inline-block", width: "100%", height: "0", borderTop: "1px solid var(--line)", verticalAlign: "middle", textIndent: "0" },
  ".cm-v-formula .katex": { fontSize: "1.1em" },
  ".cm-v-formula .katex-error": { color: "var(--danger)", fontFamily: "var(--mono)", fontSize: "0.9em" },
  ".cm-v-formula-block": { padding: "4px 0", overflowX: "auto", overflowY: "hidden", textIndent: "0", cursor: "text" },
  ".cm-v-formula-block .katex-display": { margin: "0.75rem 0" },
  ".cm-v-table": { padding: "4px 0", textIndent: "0", cursor: "text" },
  ".cm-v-table table": { margin: "0" },
  // A cell with nothing written still has the height of a line, so that a new table shows its rows.
  ".cm-v-table :is(td, th):empty::before": { content: '"\\200b"' },
  ".cm-v-figure": { display: "inline-block", width: "100%", margin: "4px 0", verticalAlign: "top", textIndent: "0", cursor: "text" },
  ".cm-v-card": {
    display: "inline-flex", alignItems: "center", flexWrap: "wrap", gap: "2px 10px", maxWidth: "100%", padding: "8px 14px", border: "1px solid var(--line)",
    borderRadius: "8px", backgroundColor: "var(--side)", fontSize: "13.5px", lineHeight: "1.4", overflowWrap: "anywhere",
  },
  ".cm-v-card-title": { fontWeight: "500" },
  // A diagram of the page is its figure, with a line under it, as in the page that is read.
  ".cm-v-diagram": { margin: "8px 0", textIndent: "0", cursor: "default" },
  ".cm-v-diagram-figure": { minHeight: "48px" },
  ".cm-v-diagram .figure-line": { display: "flex", alignItems: "center", flexWrap: "wrap", gap: "4px 12px", fontSize: "13.5px", lineHeight: "1.4" },
  "@media (max-width: 760px)": { ".cm-content": { padding: "20px 20px 96px" } },
});

/** What makes the editor of a page visual: its look, no colors of syntax, and what is drawn over the text. */
const visualParts = (figures: Figures): Extension => [
  Prec.highest(pageLook), syntaxHighlighting(HighlightStyle.define([])), drawing(figures), diagramFigures,
  EditorView.editorAttributes.of({ class: "cm-visual" }), placeholder(t("Write the page here. The buttons above give the words their form.")),
];

const mode = new Compartment();
// The Markdown shows the text as it is saved, with one line over each diagram, and a long diagram folded.
const source: Extension = [diagramLines];
const parts = Facet.define<Extension, Extension>({ combine: (values) => values[0] ?? source });

// What listens to an editor from outside it: the toolbar, which shows the format at the caret.
const watchers = new WeakMap<EditorView, Set<() => void>>();
const told = EditorView.updateListener.of((update) => {
  if (update.docChanged || update.selectionSet || syntaxTree(update.startState) !== syntaxTree(update.state)) watchers.get(update.view)?.forEach((tell) => tell());
});

/** Be told when the text or the caret of an editor changes. Answers what stops it. */
export function watch(view: EditorView, tell: () => void): () => void {
  const all = watchers.get(view) ?? new Set();
  watchers.set(view, all);
  all.add(tell);
  return () => void all.delete(tell);
}

/** What a key of the editor asks of the toolbar: its panel of a link, or the focus. */
export type Asked = "link" | "toolbar";
const askers = new WeakMap<EditorView, (what: Asked) => void>();

/** Answer the keys that open the panel of a link and that go to the toolbar. Answers what stops it. */
export function answer(view: EditorView, ask: (what: Asked) => void): () => void {
  askers.set(view, ask);
  return () => void (askers.get(view) === ask && askers.delete(view));
}

const does = (command: (state: EditorView["state"]) => Parameters<EditorView["dispatch"]>[0] | null) => (view: EditorView): boolean => {
  const spec = command(view.state);
  if (spec) view.dispatch(spec);
  // The key is the editor's also when there was nothing to do, or the browser would take it.
  return true;
};
const asks = (what: Asked) => (view: EditorView): boolean => {
  const ask = askers.get(view);
  ask?.(what);
  return ask !== undefined;
};
/** The shortcut of a heading sets it, and again makes the line text. */
const heading = (level: Level) => does((state) => setHeading(state, level !== 0 && formatsAt(state).heading === level ? 0 : level));

const keys = Prec.high(keymap.of([
  { key: KEYS.bold, run: does((state) => toggleInline(state, "bold")), preventDefault: true },
  { key: KEYS.italic, run: does((state) => toggleInline(state, "italic")), preventDefault: true },
  { key: KEYS.strike, run: does((state) => toggleInline(state, "strike")), preventDefault: true },
  { key: KEYS.code, run: does(toggleCode), preventDefault: true },
  // Outside the text this key goes to the search of the wiki. In the text it is the link, and it stops here.
  { key: KEYS.link, run: asks("link"), preventDefault: true, stopPropagation: true },
  { key: KEYS.text, run: heading(0), preventDefault: true },
  { key: KEYS.heading1, run: heading(1), preventDefault: true },
  { key: KEYS.heading2, run: heading(2), preventDefault: true },
  { key: KEYS.heading3, run: heading(3), preventDefault: true },
  { key: KEYS.numbers, run: does((state) => toggleBlock(state, "numbers")), preventDefault: true },
  { key: KEYS.bullets, run: does((state) => toggleBlock(state, "bullets")), preventDefault: true },
  { key: KEYS.tasks, run: does((state) => toggleBlock(state, "tasks")), preventDefault: true },
  { key: KEYS.quote, run: does((state) => toggleBlock(state, "quote")), preventDefault: true },
  { key: KEYS.check, run: does(toggleTask), preventDefault: true },
  { key: KEYS.toolbar, run: asks("toolbar") },
]));

/**
 * What the editor of a page adds to the editor of any text: the keys of the toolbar, and the
 * visual mode in a compartment of its own. `figures` finds what an embed shows.
 */
export function pageEditing(visual: boolean, figures: Figures): Extension {
  const visualMode = visualParts(figures);
  return [keys, told, diagramsOfPage, diagramHeld, parts.of(visualMode), mode.of(visual ? visualMode : source)];
}

/**
 * Show the page visually or as its Markdown, and draw again what depends on something outside
 * the text. The text, the caret and the history are not touched: only the compartment changes.
 */
export function showVisual(view: EditorView, visual: boolean): void {
  if ((mode.get(view.state) !== source) === visual) return view.dispatch({ effects: redraw.of(null) });
  // The line at the top of the window stays there, though the lines change their heights.
  const top = view.lineBlockAtHeight(view.scrollDOM.scrollTop).from;
  view.dispatch({ effects: [mode.reconfigure(visual ? view.state.facet(parts) : source), EditorView.scrollIntoView(top, { y: "start" })] });
}
