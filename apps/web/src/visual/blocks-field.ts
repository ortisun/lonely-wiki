// The diagrams written in the text of a page, as the editor of the page knows them: read by
// the rule of `@lonely-wiki/core/blocks` once for each text, and not at each move of the caret.
import { type EditorState, MapMode, StateEffect, StateField, type Text } from "@codemirror/state";
import { type DiagramBlock, diagramBlocks } from "@lonely-wiki/core/blocks";
import type { Kind } from "@lonely-wiki/core/kinds";

const NONE: readonly DiagramBlock[] = [];

function read(doc: Text): readonly DiagramBlock[] {
  const text = doc.toString();
  // No fence, no diagram: most texts are not read for their blocks.
  return text.includes("```") || text.includes("~~~") ? diagramBlocks(text) : NONE;
}

/** The diagrams of the text, kept while the text is the same. */
export const blocks = StateField.define<readonly DiagramBlock[]>({
  create: (state) => read(state.doc),
  update: (value, transaction) => (transaction.docChanged ? read(transaction.state.doc) : value),
});

/** The diagrams written in the text of a state, in the order of the text. */
export const blocksOf = (state: EditorState): readonly DiagramBlock[] => state.field(blocks, false) ?? read(state.doc);

// ---------------------------------------------------------------------------------------------
// The diagram that is being drawn in the editor of its kind, over the page

/** Remember the diagram that someone starts to edit, by the place where its block starts. Null forgets it. */
export const hold = StateEffect.define<number | null>();

/** Where the block that is being edited starts now, and whether someone took it out of the text. */
interface Held { at: number; gone: boolean }

/**
 * The block that is being edited: its place moves with what is written before it. A block whose
 * opening fence someone deleted, with nothing put in its place, is gone: the diagram that then
 * starts at that place is the next one of the page, and not the one that was opened.
 */
export const held = StateField.define<Held | null>({
  create: () => null,
  update(value, transaction) {
    let next = value;
    if (next && transaction.docChanged) {
      const { at } = next;
      let gone = next.gone;
      if (!gone && transaction.changes.mapPos(at, 1, MapMode.TrackAfter) === null) {
        // The fence went. With another text in its place it may be another drawing of this block.
        transaction.changes.iterChanges((from, to, _fromNow, _toNow, inserted) => {
          if (from <= at && to > at && inserted.length === 0) gone = true;
        });
      }
      next = { at: transaction.changes.mapPos(at, 1), gone };
    }
    for (const effect of transaction.effects) if (effect.is(hold)) next = effect.value === null ? null : { at: effect.value, gone: false };
    return next;
  },
});

/**
 * The block that was opened in the editor of its kind, as the text has it now, and the place
 * where it stands or stood. Without a block that is held, the place is the end of the text.
 */
export function heldBlock(state: EditorState, kind: Kind): { block: DiagramBlock | undefined; at: number } {
  const now = state.field(held, false) ?? null;
  if (!now) return { block: undefined, at: state.doc.length };
  const at = Math.min(now.at, state.doc.length);
  return { block: now.gone ? undefined : blocksOf(state).find((one) => one.start === at && one.kind === kind), at };
}
