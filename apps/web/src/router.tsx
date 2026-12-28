import { useEffect, useRef, useSyncExternalStore } from "react";

import { HistoryGuard, historyIndex, indexedState, type PopDecision } from "./history-guard.ts";
import { Icon } from "./icons.tsx";
import { takesLink } from "./link-navigation.ts";
import { hasUnsaved, setUnsaved } from "./unsaved.ts";
import { t } from "./words.ts";

const listeners = new Set<() => void>();
export { hasUnsaved, setUnsaved } from "./unsaved.ts";
// Only navigation within the wiki can use its dialog. Closing the tab still needs beforeunload.
let askToLeave: ((leave: () => void, cancel?: () => void) => void) | null = null;
const firstIndex = historyIndex(history.state);
const routes = new HistoryGuard(firstIndex ?? 0);
if (firstIndex === null) history.replaceState(indexedState(history.state, routes.current), "");
let acceptedHref = location.href;

const changed = () => {
  acceptedHref = location.href;
  for (const listener of listeners) listener();
};

function travel(decision: PopDecision): void {
  if (decision.kind === "travel" && decision.delta) history.go(decision.delta);
}

export function LeaveDialog() {
  const box = useRef<HTMLDialogElement>(null);
  const pending = useRef<(() => void) | null>(null);
  const cancelled = useRef<(() => void) | null>(null);
  useEffect(() => {
    askToLeave = (leave, cancel) => {
      pending.current = leave;
      cancelled.current = cancel ?? null;
      if (box.current && !box.current.open) box.current.showModal();
    };
    return () => { askToLeave = null; };
  }, []);
  return <dialog className="leave-dialog" ref={box} aria-labelledby="leave-title" onKeyDown={(event) => event.stopPropagation()}
    onClose={() => {
      pending.current = null;
      const cancel = cancelled.current;
      cancelled.current = null;
      cancel?.();
    }}>
    <Icon name="alert" size={26} />
    <h2 id="leave-title">{t("Leave without saving what you wrote?")}</h2>
    <div className="actions">
      <button autoFocus onClick={() => box.current?.close()}>{t("Keep editing")}</button>
      <button className="danger" onClick={() => {
        const leave = pending.current;
        pending.current = null;
        cancelled.current = null;
        box.current?.close();
        leave?.();
      }}>{t("Leave without saving")}</button>
    </div>
  </dialog>;
}

export function go(to: string, options: { replace?: boolean } = {}): void {
  if (hasUnsaved()) {
    askToLeave?.(() => navigate(to, options));
    return;
  }
  navigate(to, options);
}

function navigate(to: string, options: { replace?: boolean }): void {
  setUnsaved(false);
  const replace = Boolean(options.replace);
  const state = indexedState(history.state, routes.navigate(replace));
  history[replace ? "replaceState" : "pushState"](state, "", to);
  changed();
  if (!options.replace && !location.hash) window.scrollTo(0, 0);
}

export function useLocation(): { pathname: string; search: URLSearchParams; hash: string } {
  const href = useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => void listeners.delete(listener);
    },
    () => acceptedHref,
  );
  const { pathname, searchParams, hash } = new URL(href);
  return { pathname, search: searchParams, hash };
}

addEventListener("popstate", (event) => {
  const next = historyIndex(event.state);
  // Entries outside this SPA already pass through beforeunload.
  if (next === null) return changed();
  const decision = routes.pop(next, hasUnsaved());
  if (decision.kind === "accept") changed();
  else if (decision.kind === "travel") travel(decision);
  else if (decision.kind === "ask") {
    if (!askToLeave) return routes.cancel();
    askToLeave(() => {
      setUnsaved(false);
      travel(routes.confirm());
    }, () => routes.cancel());
  }
});

// One listener serves every link, those that React draws and those inside a page or a diagram.
document.addEventListener("click", (event) => {
  if (event.defaultPrevented || event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
  // Before the screens start, a link of the page that the server drew is the browser's.
  if (!listeners.size) return;
  const anchor = (event.target as Element).closest("a");
  const href = anchor?.getAttribute("href") ?? anchor?.getAttributeNS("http://www.w3.org/1999/xlink", "href") ?? null;
  // New tabs, named browsing contexts and downloads are the business of the browser.
  if (!href || !takesLink(href, anchor?.getAttribute("target") ?? null, Boolean(anchor?.hasAttribute("download")))) return;
  event.preventDefault();
  go(href);
});
addEventListener("beforeunload", (event) => {
  if (hasUnsaved()) event.preventDefault();
});

const encode = (path: string): string => path.split("/").map(encodeURIComponent).join("/");
export const pageUrl = (path: string): string => `/w/${encode(path)}`;
export const editUrl = (path: string): string => `/edit/${encode(path)}`;
export const historyUrl = (path: string): string => `/history/${encode(path)}`;
