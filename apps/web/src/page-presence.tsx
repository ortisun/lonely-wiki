import { useEffect, useState, type RefObject } from "react";
import { colorOf } from "./live-position.ts";
import { LivePointers } from "./live-pointers.tsx";
import { editUrl } from "./router.tsx";
import { COLORS, type Person } from "./together-state.ts";
import type { PageHandle } from "./visual/handle.ts";
import { t } from "./words.ts";

const preference = "wiki-live-pointers";
function initial() {
  try { return localStorage.getItem(preference) !== "off"; }
  catch { return true; }
}

// A normal document address is the invitation. Readers stay on the published
// version, and editors who joined the Yjs session share a different view.
export function usePagePresence(name: string, revision: number | null, editor?: RefObject<PageHandle | null>, writers?: Person[], path?: string) {
  const [enabled, enable] = useState(initial);
  const [online, connected] = useState(false);
  const [people, roster] = useState<string[]>([]);
  const [follow, track] = useState("");
  const [copied, copy] = useState(false);
  const [failed, warn] = useState(false);
  useEffect(() => { if (!people.includes(follow)) track(""); }, [people, follow]);
  useEffect(() => {
    if (!copied) return;
    const timer = setTimeout(() => copy(false), 2000);
    return () => clearTimeout(timer);
  }, [copied]);
  if (!revision || !name) return { controls: null, layer: null, listed: [] };
  const colors = new Map(writers?.map(p => [p.name, COLORS[p.color % COLORS.length]!]));
  const mode = editor ? "edit" : "read";
  const url = "/live/" + mode + "/" + revision;
  const others = people.filter(who => who !== name);
  const address = path ? new URL(editUrl(path), location.origin).href : location.href;
  const toggle = () => {
    try { localStorage.setItem(preference, enabled ? "off" : "on"); } catch { /* Only this screen. */ }
    enable(!enabled);
  };
  const controls = <div className="page-presence">
    <button type="button" className="presence-mode" onClick={toggle} aria-pressed={enabled}
      title={editor ? t("Show your pointer to other editors") : t("Share your name and pointer with other readers on this page")}>
      <svg width="15" height="16" viewBox="0 0 20 20" aria-hidden="true"><path d="M3 2L17 12L10 12L7 18Z" stroke="currentColor" fill={online ? "currentColor" : "none"} strokeLinejoin="round" strokeWidth="1.6" /></svg>
      {enabled ? online ? t("Live pointers") : t("Connecting pointers…") : t("Pointers off")}
    </button>
    {enabled && others.map(who => <button key={who} className="live-person" type="button" aria-pressed={follow === who}
      title={follow === who ? t("Stop following {name}", {name:who}) : t("Follow the pointer of {name}", {name:who})}
      onClick={() => track(follow === who ? "" : who)}>
      <span style={{backgroundColor:colors.get(who) ?? colorOf(who)}}>{Array.from(who)[0]?.toUpperCase()}</span>
      <strong>{follow === who && t("Following") + " "}{who}</strong>
    </button>)}
    <button className="quiet-button copy-page" type="button" onClick={() => {
      if (!navigator.clipboard) { warn(true); return; }
      void navigator.clipboard.writeText(address).then(() => { copy(true); warn(false); }).catch(() => warn(true));
    }}>{copied ? t("Copied") : t("Copy link")}</button>
    {failed && <input readOnly value={address} onFocus={e => e.target.select()} aria-label={t("Copy link")} />}
  </div>;
  const layer = <LivePointers key={url} url={url} editor={editor} version={revision} enabled={enabled}
    connected={connected} roster={roster} name={name} colors={colors} follow={follow} view={mode} />;
  return { controls, layer, listed: others };
}
