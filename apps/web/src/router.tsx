import { useEffect, useRef, useSyncExternalStore } from "react";

import { Icon } from "./icons.tsx";
import { t } from "./words.ts";

const listeners = new Set<() => void>();
let unsaved = false;
export const hasUnsaved = () => unsaved;

/** While this is true, leaving the screen asks first. */
export function setUnsaved(value: boolean): void {
  unsaved = value;
}
// Only navigation within the wiki can use its dialog. Closing the tab still needs beforeunload.
let askToLeave: ((leave: () => void) => void) | null = null;

export function LeaveDialog() {
  const box = useRef<HTMLDialogElement>(null);
  const pending = useRef<(() => void) | null>(null);
  useEffect(() => {
    askToLeave = (leave) => {
      pending.current = leave;
      box.current?.showModal();
    };
    return () => { askToLeave = null; };
  }, []);
  return <dialog className="leave-dialog" ref={box} aria-labelledby="leave-title" onKeyDown={(event) => event.stopPropagation()}
    onClose={() => { pending.current = null; }}>
    <Icon name="alert" size={26} />
    <h2 id="leave-title">{t("Leave without saving what you wrote?")}</h2>
    <div className="actions">
      <button autoFocus onClick={() => box.current?.close()}>{t("Keep editing")}</button>
      <button className="danger" onClick={() => {
        const leave = pending.current;
        box.current?.close();
        leave?.();
      }}>{t("Leave without saving")}</button>
    </div>
  </dialog>;
}

export function go(to: string, options: { replace?: boolean } = {}): void {
  if (unsaved) {
    askToLeave?.(() => navigate(to, options));
    return;
  }
  navigate(to, options);
}

function navigate(to: string, options: { replace?: boolean }): void {
  unsaved = false;
  history[options.replace ? "replaceState" : "pushState"](null, "", to);
  for (const listener of listeners) listener();
  if (!options.replace && !location.hash) window.scrollTo(0, 0);
}

export function useLocation(): { pathname: string; search: URLSearchParams; hash: string } {
  const href = useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      addEventListener("popstate", listener);
      return () => {
        listeners.delete(listener);
        removeEventListener("popstate", listener);
      };
    },
    () => location.href,
  );
  const { pathname, searchParams, hash } = new URL(href);
  return { pathname, search: searchParams, hash };
}

// One listener serves every link, those that React draws and those inside a page or a diagram.
document.addEventListener("click", (event) => {
  if (event.defaultPrevented || event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
  // Before the screens start, a link of the page that the server drew is the browser's.
  if (!listeners.size) return;
  const anchor = (event.target as Element).closest("a");
  const href = anchor?.getAttribute("href") ?? anchor?.getAttributeNS("http://www.w3.org/1999/xlink", "href");
  // A link that saves a file is the business of the browser, not a screen of the wiki.
  if (!href?.startsWith("/") || href.startsWith("//") || href.startsWith("/api/") || anchor?.hasAttribute("download")) return;
  event.preventDefault();
  go(href);
});
addEventListener("beforeunload", (event) => {
  if (unsaved) event.preventDefault();
});

const encode = (path: string): string => path.split("/").map(encodeURIComponent).join("/");
export const pageUrl = (path: string): string => `/w/${encode(path)}`;
export const editUrl = (path: string): string => `/edit/${encode(path)}`;
export const historyUrl = (path: string): string => `/history/${encode(path)}`;
