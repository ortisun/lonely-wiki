// How the text of a page is shown while it is written: visually, as the page will read, or as
// its Markdown. The choice is the person's, and the browser keeps it. This file is in the
// first load of the screens, so it does not bring the editor with it.
import { useState } from "react";

import { plural, t } from "../words.ts";

const MODE = "lonely-wiki-editor";
const PREVIEW = "lonely-wiki-editor-preview";
const SUGGESTIONS = "lonely-wiki-editor-suggestions";
/** On a window narrower than this, the suggestions wait for whoever asks for them. */
const ROOM = 1200;

const kept = (key: string): string | null => {
  try {
    return localStorage.getItem(key);
  } catch {
    // A browser that refuses its storage still edits: visually, as someone who chose nothing.
    return null;
  }
};
const keep = (key: string, value: string): void => {
  try {
    localStorage.setItem(key, value);
  } catch {
    // The choice then lasts for this visit.
  }
};

export interface EditorMode {
  /** Whether the text reads as the page will. Otherwise it is its Markdown. */
  visual: boolean;
  /** Whether the page is also drawn beside the text. Beside the Markdown it always is. */
  preview: boolean;
  /** Whether the suggestions are shown beside the text. */
  suggestions: boolean;
  setVisual: (visual: boolean) => void;
  setPreview: (preview: boolean) => void;
  setSuggestions: (suggestions: boolean) => void;
}

/** The mode that the person chose for the editor of a page: visual until they choose otherwise. */
export function useEditorMode(): EditorMode {
  const [visual, setVisual] = useState(() => kept(MODE) !== "markdown");
  const [beside, setBeside] = useState(() => kept(PREVIEW) === "on");
  // Shown from the start where there is room for them, and then as the person left them.
  const [suggestions, setSuggestions] = useState(() => (kept(SUGGESTIONS) ?? (typeof window !== "undefined" && window.innerWidth >= ROOM ? "on" : "off")) === "on");
  return {
    visual, preview: !visual || beside, suggestions,
    setSuggestions: (next) => { setSuggestions(next); keep(SUGGESTIONS, next ? "on" : "off"); },
    setVisual: (next) => { setVisual(next); keep(MODE, next ? "visual" : "markdown"); },
    setPreview: (next) => { setBeside(next); keep(PREVIEW, next ? "on" : "off"); },
  };
}

/**
 * The two modes of the editor of a page, whether the page is drawn beside the visual one, and
 * whether the suggestions are shown. `found` is how many suggestions wait, shown on the button.
 */
export function ModeSwitch({ mode, found = 0 }: { mode: EditorMode; found?: number }) {
  return (
    <>
      <div className="segmented" role="group" aria-label={t("How the text is shown")}>
        <button type="button" aria-pressed={mode.visual} onClick={() => mode.setVisual(true)}>{t("Visual")}</button>
        <button type="button" aria-pressed={!mode.visual} onClick={() => mode.setVisual(false)}>{t("Markdown")}</button>
      </div>
      {mode.visual && <button type="button" className="quiet-button" aria-pressed={mode.preview} onClick={() => mode.setPreview(!mode.preview)}>{t("Preview")}</button>}
      <button type="button" className="quiet-button suggestions-switch" aria-pressed={mode.suggestions} onClick={() => mode.setSuggestions(!mode.suggestions)}>
        {t("Suggestions")}{found > 0 && <span className="count" aria-label={plural(found, "{count} suggestion", "{count} suggestions")}>{found}</span>}
      </button>
    </>
  );
}
