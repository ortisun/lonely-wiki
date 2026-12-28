// The shortcuts of the toolbar of a page, in the spelling of CodeMirror, where `Mod` is Command
// on a Mac and Control elsewhere. None of them is a key that the editor used before, except
// `Mod-i`, which selected the syntax around the caret and is italic in every word processor.
export const KEYS = {
  bold: "Mod-b",
  italic: "Mod-i",
  strike: "Mod-Shift-x",
  code: "Mod-e",
  link: "Mod-k",
  text: "Mod-Alt-0",
  heading1: "Mod-Alt-1",
  heading2: "Mod-Alt-2",
  heading3: "Mod-Alt-3",
  numbers: "Mod-Shift-7",
  bullets: "Mod-Shift-8",
  tasks: "Mod-Shift-9",
  quote: "Mod-Shift-.",
  check: "Mod-Shift-Enter",
  toolbar: "Alt-F10",
} as const;

const mac = typeof navigator !== "undefined" && /Mac|iPhone|iPad|iPod/.test(navigator.platform ?? "");

const key = (name: string): string => (name.length === 1 ? name.toUpperCase() : name);

/** A shortcut as a person reads it: `⌘B` on a Mac, `Ctrl+B` elsewhere. */
export function shownKeys(keys: string): string {
  const parts = keys.split("-");
  const last = key(parts.pop() ?? "");
  if (mac) return parts.map((part) => ({ Mod: "⌘", Shift: "⇧", Alt: "⌥" })[part] ?? part).join("") + last;
  return [...parts.map((part) => (part === "Mod" ? "Ctrl" : part)), last].join("+");
}

/** A shortcut as `aria-keyshortcuts` spells it: `Meta+B`, `Control+Shift+7`. */
export function ariaKeys(keys: string): string {
  const parts = keys.split("-");
  const last = key(parts.pop() ?? "");
  return [...parts.map((part) => (part === "Mod" ? (mac ? "Meta" : "Control") : part)), last].join("+");
}
