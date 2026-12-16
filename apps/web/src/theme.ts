import { useSyncExternalStore } from "react";

export type Theme = "light" | "dark";
const KEY = "lonely-wiki-theme";
const system = matchMedia("(prefers-color-scheme: dark)");
const listeners = new Set<() => void>();

const chosen = (): Theme | null => {
  const value = localStorage.getItem(KEY);
  return value === "light" || value === "dark" ? value : null;
};
const current = (): Theme => chosen() ?? (system.matches ? "dark" : "light");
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
    localStorage.setItem(KEY, current() === "dark" ? "light" : "dark");
    apply();
  }];
}
