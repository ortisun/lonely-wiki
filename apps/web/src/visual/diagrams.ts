// The diagrams written in the text of a page, in the editor of the page. A block named by a
// kind of diagram is found by the rule of `@lonely-wiki/core/blocks`, the one the server
// uses. In the visual mode the block is its figure, with Edit and Remove, and never its
// source. In the Markdown the text stays as it is saved, under one line that names the kind
// and the size of the diagram, with Edit and a way to fold it: a long one starts folded. In
// both, the line offers to make the diagram a document, while the editor says that it can.
//
// The figure is drawn by the screens, with the same components that draw it in a page, so
// this module only keeps the places and tells whoever draws there.
import { type EditorState, type Extension, type Range, RangeSet, RangeValue, StateEffect, StateField } from "@codemirror/state";
import { Decoration, type DecorationSet, EditorView, WidgetType } from "@codemirror/view";
import { type DiagramBlock, diagramBlock } from "@lonely-wiki/core/blocks";
import type { Kind } from "@lonely-wiki/core/kinds";

import { isLong, removalOf, sizeOf } from "../diagrams/blocks.ts";
import { documentExtension } from "../diagrams/make-document.ts";
import { fileSize } from "../diagrams/size.ts";
import { kindName } from "../kind-names.ts";
import { plural, t } from "../words.ts";
import { blocks, blocksOf, hold, held, heldBlock, offer, offered } from "./blocks-field.ts";

export { blocksOf, embedHeld, heldBlock } from "./blocks-field.ts";

/** A place of the editor where the screens draw a diagram. */
export interface DiagramPlace { id: number; holder: HTMLElement; kind: Kind; content: string }

/** What stands outside the editor and serves its diagrams: the editor of a block, and what draws the figures. */
export interface DiagramHost {
  /** Open the editor of the diagram that starts at this place of the text. */
  edit: (from: number) => void;
  /** Make a document of the diagram that starts at this place of the text. */
  document: (from: number) => void;
  /** Called when the places where a diagram is drawn changed. */
  drawn: (places: readonly DiagramPlace[]) => void;
}

interface Hosted { host: DiagramHost; places: Set<DiagramPlace>; told: boolean }
const hosts = new WeakMap<EditorView, Hosted>();
// An editor draws its first diagrams while it is made, before anyone serves them: the places
// are kept by the editor, and whoever comes to serve it finds them.
const drawnIn = new WeakMap<EditorView, Set<DiagramPlace>>();
const placesOf = (view: EditorView): Set<DiagramPlace> => {
  const known = drawnIn.get(view);
  if (known) return known;
  const fresh = new Set<DiagramPlace>();
  drawnIn.set(view, fresh);
  return fresh;
};
let made = 0;

/** Serve the diagrams of an editor. Answers what stops it. */
export function hostDiagrams(view: EditorView, host: DiagramHost): () => void {
  const hosted: Hosted = { host, places: placesOf(view), told: false };
  hosts.set(view, hosted);
  tell(view);
  return () => void (hosts.get(view) === hosted && hosts.delete(view));
}

/** The places change while the editor draws itself, so whoever draws there is told once, after it. */
function tell(view: EditorView): void {
  const hosted = hosts.get(view);
  if (!hosted || hosted.told) return;
  hosted.told = true;
  queueMicrotask(() => {
    hosted.told = false;
    if (hosts.get(view) === hosted) hosted.host.drawn([...hosted.places]);
  });
}

/** A button of the line of a diagram. It keeps the caret where it is, and the keyboard reaches it with Tab. */
function button(words: string, name: string, act: () => void): HTMLButtonElement {
  const made = document.createElement("button");
  made.type = "button";
  made.className = "quiet-button";
  made.textContent = words;
  made.setAttribute("aria-label", name);
  made.addEventListener("mousedown", (event) => event.preventDefault());
  made.addEventListener("click", (event) => {
    event.preventDefault();
    act();
  });
  return made;
}

/** The buttons of a line, kept together at its end. */
function actions(...buttons: HTMLButtonElement[]): HTMLElement {
  const group = document.createElement("span");
  group.className = "cm-diagram-actions";
  group.append(...buttons);
  return group;
}

/** The diagram that starts where a widget stands, as the text is now. */
const blockAt = (view: EditorView, dom: HTMLElement): DiagramBlock | undefined => {
  const at = view.posAtDOM(dom);
  return blocksOf(view.state).find((block) => block.start === at);
};

/** Take a diagram out of the text, with one of the empty lines around it, as one change that Undo brings back. */
function remove(view: EditorView, block: DiagramBlock): void {
  const change = removalOf(view.state.doc.toString(), block);
  view.dispatch({ changes: change, selection: { anchor: change.from }, scrollIntoView: true, userEvent: "delete" });
  view.focus();
}

const places = new WeakMap<HTMLElement, { place: DiagramPlace; watch: ResizeObserver; view: EditorView }>();

/** The button that makes a document of a diagram, in the line of the diagram in either mode. */
const documentButton = (view: EditorView, name: string, block: () => DiagramBlock | undefined): HTMLButtonElement =>
  button(t("Make it a document"), t("Make a document of this diagram: {kind}", { kind: name }), () => {
    const found = block();
    if (found) hosts.get(view)?.host.document(found.start);
  });

/** Whether the line of a diagram offers to make it a document: its kind has documents, and the editor offers it now. */
const offersDocument = (state: EditorState, kind: Kind): boolean => documentExtension(kind) !== null && (state.field(offered, false) ?? false);

/** A diagram of the page in the visual mode: its figure, and under it its kind with Edit, Make it a document and Remove. */
export class DiagramBox extends WidgetType {
  readonly kind: Kind;
  readonly content: string;
  /** Whether the line offers to make the diagram a document. */
  readonly offers: boolean;
  constructor(kind: Kind, content: string, offers: boolean) {
    super();
    [this.kind, this.content, this.offers] = [kind, content, offers];
  }
  override eq(other: DiagramBox): boolean { return other.kind === this.kind && other.content === this.content && other.offers === this.offers; }
  toDOM(view: EditorView): HTMLElement {
    const box = document.createElement("div");
    box.className = "cm-v-diagram";
    box.setAttribute("role", "group");
    box.setAttribute("aria-label", kindName(this.kind));
    const holder = box.appendChild(document.createElement("div"));
    holder.className = "cm-v-diagram-figure";
    const line = box.appendChild(document.createElement("div"));
    line.className = "figure-line";
    const what = line.appendChild(document.createElement("span"));
    what.className = "quiet";
    what.textContent = kindName(this.kind);
    const name = kindName(this.kind);
    line.append(actions(
      button(t("Edit"), t("Edit this diagram: {kind}", { kind: name }), () => {
        const block = blockAt(view, box);
        if (block) hosts.get(view)?.host.edit(block.start);
      }),
      ...(this.offers ? [documentButton(view, name, () => blockAt(view, box))] : []),
      button(t("Remove"), t("Remove this diagram: {kind}", { kind: name }), () => {
        const block = blockAt(view, box);
        if (block) remove(view, block);
      }),
    ));
    const place: DiagramPlace = { id: ++made, holder, kind: this.kind, content: this.content };
    // The figure has its height only when it is drawn, and the editor has to measure its lines again.
    const watch = new ResizeObserver(() => view.requestMeasure());
    watch.observe(box);
    places.set(box, { place, watch, view });
    placesOf(view).add(place);
    tell(view);
    return box;
  }
  override destroy(dom: HTMLElement): void {
    const kept = places.get(dom);
    if (!kept) return;
    kept.watch.disconnect();
    if (placesOf(kept.view).delete(kept.place)) tell(kept.view);
  }
  override get estimatedHeight(): number { return 240; }
  // The buttons of the line answer the pointer and the keys themselves.
  override ignoreEvent(): boolean { return true; }
}

// ---------------------------------------------------------------------------------------------
// The Markdown of a page: one line over each diagram, and a long diagram folded under it

/** Open a diagram that is folded, or fold one that is open: the place where its block starts. */
const toggle = StateEffect.define<number>();

/** The diagrams whose fold the person changed, each by the place where its block starts. */
const toggled = StateField.define<readonly number[]>({
  create: () => [],
  update(value, transaction) {
    let next = transaction.docChanged ? value.map((at) => transaction.changes.mapPos(at, 1)) : value;
    for (const effect of transaction.effects) {
      if (effect.is(toggle)) next = next.includes(effect.value) ? next.filter((at) => at !== effect.value) : [...next, effect.value];
    }
    return next;
  },
});

/** Whether the Markdown shows a diagram folded: a long one, until the person opens it, and a short one that the person folded. */
export const isFolded = (state: EditorState, block: DiagramBlock): boolean =>
  isLong(block.content) !== (state.field(toggled, false) ?? []).includes(block.start);

/** The line over a diagram in the Markdown: its kind and its size, Edit, and what folds or opens its text. */
class BlockLine extends WidgetType {
  readonly kind: Kind;
  readonly lines: number;
  readonly bytes: number;
  readonly folded: boolean;
  /** Whether the line offers to make the diagram a document. */
  readonly offers: boolean;
  constructor(block: DiagramBlock, folded: boolean, offers: boolean) {
    super();
    const { lines, bytes } = sizeOf(block.content);
    [this.kind, this.lines, this.bytes, this.folded, this.offers] = [block.kind, lines, bytes, folded, offers];
  }
  override eq(other: BlockLine): boolean {
    return other.kind === this.kind && other.lines === this.lines && other.bytes === this.bytes && other.folded === this.folded && other.offers === this.offers;
  }
  toDOM(view: EditorView): HTMLElement {
    const line = document.createElement("div");
    line.className = this.folded ? "cm-diagram-line folded" : "cm-diagram-line";
    line.setAttribute("role", "group");
    const name = kindName(this.kind);
    line.setAttribute("aria-label", name);
    const what = line.appendChild(document.createElement("strong"));
    what.textContent = name;
    const size = line.appendChild(document.createElement("span"));
    size.className = "quiet";
    size.textContent = `${plural(this.lines, "{count} line", "{count} lines")}, ${fileSize(this.bytes)}`;
    const block = (): DiagramBlock | undefined => blockAt(view, line);
    line.append(actions(
      button(t("Edit"), t("Edit this diagram: {kind}", { kind: name }), () => {
        const found = block();
        if (found) hosts.get(view)?.host.edit(found.start);
      }),
      ...(this.offers ? [documentButton(view, name, block)] : []),
      button(this.folded ? t("Show the text") : t("Hide the text"), this.folded ? t("Show the text of this diagram: {kind}", { kind: name }) : t("Hide the text of this diagram: {kind}", { kind: name }), () => {
        const found = block();
        if (!found) return;
        // The caret leaves a text that is about to be folded.
        const inside = view.state.selection.main.head > found.start && view.state.selection.main.head <= found.end;
        view.dispatch({ effects: toggle.of(found.start), ...(inside && !this.folded ? { selection: { anchor: found.start } } : {}) });
      }),
    ));
    return line;
  }
  override ignoreEvent(): boolean { return true; }
}

class Atom extends RangeValue {}
const atom = new Atom();

interface Lines { drawn: DecorationSet; whole: RangeSet<Atom> }

function linesOf(state: EditorState): Lines {
  const drawn: Range<Decoration>[] = [];
  const whole: Range<Atom>[] = [];
  for (const block of blocksOf(state)) {
    const folded = isFolded(state, block);
    const widget = new BlockLine(block, folded, offersDocument(state, block.kind));
    if (folded && block.end > block.start) {
      drawn.push(Decoration.replace({ widget, block: true }).range(block.start, block.end));
      whole.push(atom.range(block.start, block.end));
    } else drawn.push(Decoration.widget({ widget, block: true, side: -1 }).range(block.start));
  }
  return { drawn: Decoration.set(drawn, true), whole: RangeSet.of(whole, true) };
}

const lines = StateField.define<Lines>({
  create: linesOf,
  update(value, transaction) {
    const again = transaction.docChanged || transaction.effects.some((effect) => effect.is(toggle) || effect.is(offer));
    return again ? linesOf(transaction.state) : value;
  },
  provide: (field) => [
    EditorView.decorations.from(field, (value) => value.drawn),
    // The caret goes over a folded diagram as over one character, and never stands inside it.
    EditorView.atomicRanges.of((view) => view.state.field(field, false)?.whole ?? RangeSet.empty),
  ],
});

/** What the Markdown of a page adds for its diagrams: the line over each one, and the fold of a long one. */
export const diagramLines: Extension = [toggled, lines];

/** What the visual mode adds for its diagrams: the caret goes over a figure as over one character. */
export const diagramFigures: Extension = EditorView.atomicRanges.of((view) =>
  RangeSet.of(blocksOf(view.state).filter((block) => block.end > block.start).map((block) => atom.range(block.start, block.end)), true));

/** What every editor of a page keeps for its diagrams, in either mode: where they are, and whether one can become a document. */
export const diagramsOfPage: Extension = [blocks, offered];

/** The diagram that the visual mode draws for a block, with the buttons that the editor offers now. */
export const diagramBox = (state: EditorState, kind: Kind, content: string): DiagramBox => new DiagramBox(kind, content, offersDocument(state, kind));

/** Whether a change of the editor changes what the line of a diagram offers. */
export const offerChanged = (effects: readonly StateEffect<unknown>[]): boolean => effects.some((effect) => effect.is(offer));

/** Offer, or stop offering, to make a document of a diagram of the page. */
export function offerDocuments(view: EditorView, on: boolean): void {
  if ((view.state.field(offered, false) ?? false) !== on) view.dispatch({ effects: offer.of(on) });
}

// ---------------------------------------------------------------------------------------------
// The diagram that is being drawn in the editor of its kind, over the page

/** What the editor of a page keeps of the diagram that is drawn over it. */
export const diagramHeld: Extension = held;

/** Start to edit the diagram that starts at this place: the place is followed while the text changes. */
export function holdDiagram(view: EditorView, from: number | null): void {
  view.dispatch({ effects: hold.of(from) });
}

/** Put a text on lines of its own at a place, or where the caret is, never inside the properties or a diagram. */
export function putOnOwnLines(view: EditorView, text: string, where?: number): void {
  const all = view.state.doc.toString();
  // A cursor that never left the start says nothing about where: the end of the page is the safe place.
  let at = where ?? (view.state.selection.main.from || all.length);
  // The properties at the top of a page are not text, and an embed inside them would break them.
  const properties = /^---\n[\s\S]*?\n---[ \t]*(?:\n|$)/.exec(all);
  if (properties && at < properties[0].length) at = properties[0].length;
  // Inside a diagram it would be a line of the diagram: it goes after it.
  const inside = blocksOf(view.state).find((block) => at > block.start && at < block.end);
  if (inside) at = inside.end;
  // On lines of its own, so that it is a figure and not a word of the paragraph around it.
  const [before, after] = [all.slice(0, at), all.slice(at)];
  const lead = before === "" || before.endsWith("\n\n") ? "" : before.endsWith("\n") ? "\n" : "\n\n";
  const trail = after === "" || after.startsWith("\n") ? "\n" : "\n\n";
  view.dispatch({ changes: { from: at, insert: lead + text + trail }, selection: { anchor: at + lead.length + text.length + 1 }, scrollIntoView: true });
  view.focus();
}

/** What someone drew over the page: a new diagram, or another drawing for the block they opened. */
export interface Drew {
  kind: Kind;
  content: string;
  /** The drawing that the block had when its editor opened. Null for a new diagram. */
  was: string | null;
}

/**
 * Write in the text what someone drew, as one change of the text, which is one change for the
 * people who write the page together. A new diagram goes where the caret is. Another drawing
 * replaces the block that was opened, wherever the text moved it meanwhile.
 *
 * When someone else changed that same block meanwhile, nothing is written and the answer is
 * "changed": the person chooses, and `how` says it, to replace their drawing or to keep it
 * and add this one after it. A block that is gone gets the drawing where it stood.
 */
export function putDiagram(view: EditorView, drew: Drew, how?: "replace" | "after"): "done" | "changed" {
  const text = diagramBlock(drew.kind, drew.content);
  if (drew.was === null) {
    putOnOwnLines(view, text);
    return "done";
  }
  const { block, at } = heldBlock(view.state, drew.kind);
  if (!block) putOnOwnLines(view, text, at);
  else if (block.content !== drew.was && !how) return "changed";
  else if (block.content !== drew.was && how === "after") putOnOwnLines(view, text, block.end);
  else {
    view.dispatch({ changes: { from: block.start, to: block.end, insert: text }, selection: { anchor: block.start }, scrollIntoView: true });
    view.focus();
  }
  holdDiagram(view, null);
  return "done";
}
