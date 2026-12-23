import { useSyncExternalStore } from "react";

export type Theme = "light" | "dark";
const KEY = "lonely-wiki-theme";
const system = matchMedia("(prefers-color-scheme: dark)");
const listeners = new Set<() => void>();

const chosen = (): Theme | null => {
  const value = localStorage.getItem(KEY);
  return value === "light" || value === "dark" ? value : null;
};
/** While a page is drawn again for paper, which is always light. */
let paper = false;
const screen = (): Theme => chosen() ?? (system.matches ? "dark" : "light");
const current = (): Theme => (paper ? "light" : screen());
const apply = (): void => {
  document.documentElement.dataset.theme = current();
  for (const listener of listeners) listener();
};
system.addEventListener("change", apply);
apply();

export function useTheme(): [Theme, () => void] {
  const theme = useSyncExternalStore((listener) => {
    listeners.add(listener);
    return () => listeners.delete(listener);
  }, current);
  return [theme, () => {
    localStorage.setItem(KEY, screen() === "dark" ? "light" : "dark");
    apply();
  }];
}

/** The theme of the screen, whatever is being printed: for a frame that paper does not show, which would start again if its theme changed. */
export function useScreenTheme(): Theme {
  return useSyncExternalStore((listener) => {
    listeners.add(listener);
    return () => listeners.delete(listener);
  }, screen);
}

/**
 * Open the print dialog of the browser, where "Save as PDF" makes the PDF. Paper is light and
 * a diagram is drawn for its theme, so in the dark theme the page is first drawn again in the
 * light one, and the theme of the person returns when the dialog closes.
 */
export async function printOnPaper(): Promise<void> {
  if (screen() === "dark" && !paper) {
    paper = true;
    apply();
    addEventListener("afterprint", () => {
      paper = false;
      apply();
    }, { once: true });
    await settled();
    await framesDrawn();
  }
  window.print();
}

/** Wait until the page stops changing: each diagram is drawn again a moment after the theme changes. */
function settled(quiet = 300, most = 4000): Promise<void> {
  return new Promise((resolve) => {
    const done = (): void => {
      observer.disconnect();
      clearTimeout(timer);
      clearTimeout(limit);
      resolve();
    };
    const observer = new MutationObserver(() => {
      clearTimeout(timer);
      timer = setTimeout(done, quiet);
    });
    let timer = setTimeout(done, quiet);
    const limit = setTimeout(done, most);
    observer.observe(document.body, { childList: true, subtree: true, attributes: true });
  });
}

/** Wait for each diagram of draw.io, which loads again in a frame and says when it has drawn. */
async function framesDrawn(most = 6000): Promise<void> {
  const until = Date.now() + most;
  const waiting = (): boolean => document.querySelector("iframe.drawio:not([data-drawn])") !== null;
  if (!waiting()) return;
  while (waiting() && Date.now() < until) await new Promise((resolve) => setTimeout(resolve, 100));
  await new Promise((resolve) => setTimeout(resolve, 150));
}
