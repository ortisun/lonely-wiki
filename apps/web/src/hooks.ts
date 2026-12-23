import { useCallback, useEffect, useRef, useState, useSyncExternalStore } from "react";

import { get } from "./api.ts";
import { locale } from "./words.ts";

export interface Loaded<T> {
  data: T | null;
  error: Error | null;
  reload: () => void;
}

/** Load an address of the API. The data of the address before stays until the next arrives. */
export function useApi<T>(path: string | null): Loaded<T> {
  const [state, setState] = useState<{ data: T | null; error: Error | null; path: string | null }>({ data: null, error: null, path: null });
  const [turn, setTurn] = useState(0);
  useEffect(() => {
    if (path === null) return;
    let current = true;
    get<T>(path).then(
      (data) => current && setState({ data, error: null, path }),
      (error: Error) => current && setState({ data: null, error, path }),
    );
    return () => {
      current = false;
    };
  }, [path, turn]);
  return { data: state.data, error: state.error, reload: useCallback(() => setTurn((value) => value + 1), []) };
}

/** A value once it stops changing, for a question that costs too much to ask at each key. */
export function useSettled<T>(value: T, delay = 400): T {
  const [settled, setSettled] = useState(value);
  useEffect(() => {
    const timer = setTimeout(() => setSettled(value), delay);
    return () => clearTimeout(timer);
  }, [value, delay]);
  return settled;
}

/** Run an action once at a time, and keep the reason when it fails. */
export function useAction(): { busy: boolean; error: string; run: (action: () => Promise<void>) => Promise<void>; clear: () => void } {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const running = useRef(false);
  const run = useCallback(async (action: () => Promise<void>) => {
    if (running.current) return;
    running.current = true;
    setBusy(true);
    setError("");
    try {
      await action();
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : String(reason));
    } finally {
      running.current = false;
      setBusy(false);
    }
  }, []);
  return { busy, error, run, clear: useCallback(() => setError(""), []) };
}

export function useDebounced<T>(value: T, delay: number): T {
  const [settled, setSettled] = useState(value);
  useEffect(() => {
    const timer = setTimeout(() => setSettled(value), delay);
    return () => clearTimeout(timer);
  }, [value, delay]);
  return settled;
}

/** How a wiki is called until its owner gives it a name. */
export const PRODUCT = "lonely-wiki";

let wikiName = "";
const titles = new Set<() => void>();

/** The name that the owner gave the wiki, for the title of the tab. The shell and the sign-in page tell it. */
export function setWikiName(name: string): void {
  if (name === wikiName) return;
  wikiName = name;
  for (const listener of titles) listener();
}

const listen = (listener: () => void) => {
  titles.add(listener);
  return () => void titles.delete(listener);
};

export function useTitle(title: string): void {
  const wiki = useSyncExternalStore(listen, () => wikiName) || PRODUCT;
  useEffect(() => {
    document.title = title ? `${title} · ${wiki}` : wiki;
  }, [title, wiki]);
}

const formatter = new Intl.DateTimeFormat(locale, { dateStyle: "medium", timeStyle: "short" });
export const when = (value: string): string => formatter.format(new Date(value));
const days = new Intl.DateTimeFormat(locale, { dateStyle: "medium" });
/** The day alone, where the hour would be noise. */
export const day = (value: string): string => days.format(new Date(value));
