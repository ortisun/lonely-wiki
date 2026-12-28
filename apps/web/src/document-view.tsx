import { useEffect, useRef, useState } from "react";
import { flushSync } from "react-dom";

import { documentKey } from "./document-keys.ts";
import { Icon } from "./icons.tsx";
import { t } from "./words.ts";

export function useDocumentView(enabled: boolean, canPresent: boolean, present: (on: boolean) => void) {
  const [wide, widen] = useState(false);
  const [full, setFull] = useState(false);
  const [error, setError] = useState(false);
  const owner = useRef(false);
  const expanded = wide || full;
  const available = !!document.fullscreenEnabled;

  async function fullscreen() {
    if (!available || (document.fullscreenElement && !owner.current)) return;
    setError(false);
    try {
      if (document.fullscreenElement) await document.exitFullscreen();
      else {
        owner.current = true;
        await document.documentElement.requestFullscreen();
      }
    } catch {
      owner.current = false;
      setError(true);
    }
  }
  function expand() {
    setError(false);
    widen(!expanded);
    if (full) void fullscreen();
  }

  useEffect(() => {
    function changed() {
      if (!document.fullscreenElement) owner.current = false;
      setFull(owner.current && document.fullscreenElement === document.documentElement);
    }
    document.addEventListener("fullscreenchange", changed);
    return () => {
      document.removeEventListener("fullscreenchange", changed);
      if (owner.current && document.fullscreenElement === document.documentElement) void document.exitFullscreen().catch(() => undefined);
    };
  }, []);

  useEffect(() => {
    if (!enabled) return;
    function key(event: KeyboardEvent) {
      if (document.querySelector("dialog[open], .overlay, .choices-popover, .passage-box") || window.getSelection()?.toString()) return;
      // Restore the sidebar before its search shortcut focuses the field.
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k" && expanded) {
        flushSync(() => { widen(false); setFull(false); });
        if (owner.current) void fullscreen();
        return;
      }
      switch (documentKey(event)) {
        case "expand": expand(); break;
        case "restore":
          if (!expanded || full) return;
          widen(false);
          break;
        case "fullscreen":
          if (!available) return;
          void fullscreen();
          break;
        case "present":
          if (!canPresent) return;
          present(true);
          break;
        default: return;
      }
      event.preventDefault();
    }
    window.addEventListener("keydown", key, true);
    return () => window.removeEventListener("keydown", key, true);
  }, [enabled, canPresent, present, available, expanded, full]);

  const label = expanded ? t("Restore layout") : t("Expand view");
  const screenLabel = full ? t("Exit full screen") : t("Full screen");
  const controls = <div className="document-view">
    <button type="button" className="quiet-button" aria-keyshortcuts="E" title={label + " (E)"} onClick={expand}>
      <Icon name={expanded ? "collapseWidth" : "expandWidth"} /><span>{label}</span>
    </button>
    {available && <button type="button" className="icon-button" aria-label={screenLabel} aria-keyshortcuts="F"
      title={screenLabel + " (F)"} onClick={() => void fullscreen()}><Icon name={full ? "shrink" : "fullscreen"} /></button>}
  </div>;
  return { expanded, controls, error };
}
