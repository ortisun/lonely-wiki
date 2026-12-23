import { useCallback, useEffect, useRef, useState } from "react";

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

export function useTitle(title: string): void {
  useEffect(() => {
    document.title = title ? `${title} · lonely-wiki` : "lonely-wiki";
  }, [title]);
}

const formatter = new Intl.DateTimeFormat(locale, { dateStyle: "medium", timeStyle: "short" });
export const when = (value: string): string => formatter.format(new Date(value));
const days = new Intl.DateTimeFormat(locale, { dateStyle: "medium" });
/** The day alone, where the hour would be noise. */
export const day = (value: string): string => days.format(new Date(value));
