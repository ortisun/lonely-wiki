/** Reading shortcuts must leave editing, selection, native controls and browser commands alone. */
export function documentKey(event: KeyboardEvent): "expand" | "fullscreen" | "present" | "restore" | null {
  if (event.defaultPrevented || event.isComposing || event.repeat || event.ctrlKey || event.altKey || event.shiftKey || event.metaKey) return null;
  const target = event.target as HTMLElement | null;
  if (target?.isContentEditable || target?.closest?.(
    "input, textarea, select, audio, video, [role=textbox], [role=combobox], [role=listbox], [role=menu], [role=slider], [role=grid], [role=tree], [contenteditable=true], .cm-editor",
  )) return null;
  switch (event.key.toLowerCase()) {
    case "e": return "expand";
    case "f": return "fullscreen";
    case "p": return "present";
    case "escape": return "restore";
    default: return null;
  }
}
