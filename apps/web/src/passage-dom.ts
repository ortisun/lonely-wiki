// The text of a page as it is on the screen, and the passages marked in it. The server reads
// the same text from the HTML it drew (`textOf`), so words chosen here are found there. What the
// screens add to the page afterwards, a diagram in its place, is not part of that text.
import type { Stretch } from "@lonely-wiki/core/passages";

/** Where the screens draw what the server did not write. */
const ADDED = ".embed, .mermaid-block, .diagram-block, .waiting";

interface Place {
  node: Text;
  offset: number;
}

/** The text of a page, every run of white space as one space, and where each character is. */
export interface Read {
  text: string;
  places: Place[];
}

export function readText(root: HTMLElement): Read {
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT, {
    acceptNode: (node) => (node.parentElement?.closest(ADDED) ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT),
  });
  const text: string[] = [];
  const places: Place[] = [];
  let space = false;
  for (let node = walker.nextNode() as Text | null; node; node = walker.nextNode() as Text | null) {
    for (let offset = 0; offset < node.data.length; offset++) {
      const char = node.data[offset] ?? "";
      const white = /\s/.test(char);
      if (white && space) continue;
      space = white;
      text.push(white ? " " : char);
      places.push({ node, offset });
    }
  }
  return { text: text.join(""), places };
}

/** The first place for which a test holds, when it holds for every place after it too. */
function first(places: readonly Place[], test: (place: Place) => boolean): number {
  let [low, high] = [0, places.length];
  while (low < high) {
    const middle = (low + high) >> 1;
    if (test(places[middle] as Place)) high = middle;
    else low = middle + 1;
  }
  return low;
}

/** The stretch of the text that a selection covers, or nothing. */
export function stretchOf({ places }: Read, range: Range): Stretch | null {
  const start = first(places, ({ node, offset }) => range.comparePoint(node, offset) >= 0);
  const end = first(places, ({ node, offset }) => range.comparePoint(node, offset + 1) > 0);
  return end > start ? { start, end } : null;
}

/** What is marked at a stretch of the text. */
export interface Piece extends Stretch {
  /** The highlight of the reader here. */
  mine: number | null;
  /** Which of the passages that many people highlighted is here, and how many did. */
  popular: number | null;
  people: number;
  /** The conversations about these words. */
  comments: number[];
  /** Whether something starts here: the keyboard stops once at each thing. */
  opens: boolean;
}

export type Item = Stretch & ({ kind: "mine"; id: number } | { kind: "popular"; index: number; people: number } | { kind: "comment"; id: number });

/**
 * Cut what is marked into stretches that do not overlap, each with everything marked on it.
 *
 * ```ts
 * pieces([{ kind: "mine", id: 7, start: 0, end: 10 }, { kind: "comment", id: 2, start: 5, end: 20 }]);
 * // three pieces: 0 to 5 mine, 5 to 10 both, 10 to 20 the comment
 * ```
 */
export function pieces(items: readonly Item[]): Piece[] {
  const cuts = [...new Set(items.flatMap(({ start, end }) => [start, end]))].sort((a, b) => a - b);
  const found: Piece[] = [];
  for (const [index, start] of cuts.entries()) {
    const end = cuts[index + 1];
    if (end === undefined) break;
    const here = items.filter((one) => one.start <= start && one.end >= end);
    if (!here.length) continue;
    const many = here.find((one) => one.kind === "popular");
    found.push({
      start, end, mine: here.find((one) => one.kind === "mine")?.id ?? null, popular: many?.index ?? null, people: many?.people ?? 0,
      comments: here.flatMap((one) => (one.kind === "comment" ? [one.id] : [])), opens: here.some((one) => one.start === start),
    });
  }
  return found;
}

/** Mark each piece in the page. One piece is several marks when it crosses the marks of the text. */
export function wrap({ places }: Read, marked: readonly Piece[]): void {
  type Cut = { node: Text; from: number; to: number; piece: Piece; first: boolean };
  const cuts = new Map<Text, Cut[]>();
  for (const piece of marked) {
    const own: Cut[] = [];
    for (let at = piece.start; at < piece.end; at++) {
      const place = places[at];
      if (!place) break;
      const last = own.at(-1);
      if (last?.node === place.node) {
        last.to = place.offset + 1;
        continue;
      }
      const cut = { node: place.node, from: place.offset, to: place.offset + 1, piece, first: false };
      own.push(cut);
      cuts.set(place.node, [...(cuts.get(place.node) ?? []), cut]);
    }
    // The first mark with words is where the keyboard stops, and where the count is written.
    const opening = own.find(({ node, from, to }) => node.data.slice(from, to).trim());
    if (opening) opening.first = true;
  }
  for (const [node, list] of cuts) {
    // From the end of the node to its start, so that the places before a cut stay where they are.
    for (const { from, to, piece, first: opening } of list.sort((a, b) => b.from - a.from)) {
      if (to < node.data.length) node.splitText(to);
      const words = from > 0 ? node.splitText(from) : node;
      // White space between two blocks is not marked: a mark between the rows of a table would break it.
      if (!words.data.trim()) continue;
      const mark = document.createElement("mark");
      mark.className = ["hl", piece.mine !== null && "hl-mine", piece.popular !== null && "hl-popular", piece.comments.length > 0 && "hl-comment"].filter(Boolean).join(" ");
      if (piece.mine !== null) mark.dataset.mine = String(piece.mine);
      if (piece.popular !== null) mark.dataset.popular = String(piece.popular);
      if (piece.comments.length) mark.dataset.comments = piece.comments.join(" ");
      if (opening && piece.opens) {
        mark.tabIndex = 0;
        if (piece.popular !== null) mark.dataset.count = String(piece.people);
      }
      words.replaceWith(mark);
      mark.append(words);
    }
  }
}

/** Take the marks away, and leave the text as the server wrote it. */
export function unwrap(root: HTMLElement): void {
  const loose: Text[] = [];
  for (const mark of root.querySelectorAll("mark.hl")) {
    for (const child of [...mark.childNodes]) {
      mark.before(child);
      if (child instanceof Text) loose.push(child);
    }
    mark.remove();
  }
  // Only the pieces that were cut are joined again. `normalize()` would also join the text that
  // React keeps inside a diagram, and React would lose it.
  for (const text of loose) {
    if (!text.isConnected) continue;
    let start = text;
    while (start.previousSibling instanceof Text) start = start.previousSibling;
    while (start.nextSibling instanceof Text) {
      start.appendData(start.nextSibling.data);
      start.nextSibling.remove();
    }
  }
}
