// What the editor of a text gives to what stands outside it: the button that inserts a figure,
// and the toolbar of a page. It is filled when the editor is ready, which is after the toolbar
// was drawn, so whoever needs it is told when it changes.
import type { EditorView } from "@codemirror/view";

export interface PageHandle {
  /** Put a text where the cursor is, on lines of its own. */
  insert: (text: string) => void;
  view: EditorView;
}

export interface Watched<T> {
  current: T | null;
  /** Be told when `current` changes. Answers what stops it. */
  subscribe: (tell: () => void) => () => void;
}

/** A place for one value, as the `ref` of React is, that tells whoever asked when the value changes. */
export function watched<T>(): Watched<T> {
  let value: T | null = null;
  const tells = new Set<() => void>();
  return {
    get current() { return value; },
    set current(next: T | null) {
      value = next;
      for (const tell of [...tells]) tell();
    },
    subscribe(tell) {
      tells.add(tell);
      return () => void tells.delete(tell);
    },
  };
}
