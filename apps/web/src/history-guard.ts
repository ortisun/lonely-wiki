const INDEX = "__wikiRouteIndex";

export type PopDecision =
  | { kind: "accept" }
  | { kind: "travel"; delta: number }
  | { kind: "ask" }
  | { kind: "ignore" };

interface Pending { origin: number; destination: number; asking: boolean }

/** State machine for returning to a protected SPA entry before asking an asynchronous question. */
export class HistoryGuard {
  current: number;
  private pending: Pending | null = null;

  constructor(current: number) {
    this.current = current;
  }

  navigate(replace: boolean): number {
    if (!replace) this.current += 1;
    return this.current;
  }

  pop(next: number, unsaved: boolean): PopDecision {
    if (this.pending) {
      if (next !== this.pending.origin) return { kind: "travel", delta: this.pending.origin - next };
      this.current = next;
      if (this.pending.asking) return { kind: "ignore" };
      this.pending.asking = true;
      return { kind: "ask" };
    }
    // Hash entries can share one route index and never unmount the editor.
    if (next === this.current) return { kind: "accept" };
    if (!unsaved) {
      this.current = next;
      return { kind: "accept" };
    }
    this.pending = { origin: this.current, destination: next, asking: false };
    return { kind: "travel", delta: this.current - next };
  }

  confirm(): PopDecision {
    const pending = this.pending;
    this.pending = null;
    if (!pending) return { kind: "ignore" };
    return { kind: "travel", delta: pending.destination - pending.origin };
  }

  cancel(): void {
    this.pending = null;
  }
}

export function historyIndex(state: unknown): number | null {
  if (!state || typeof state !== "object") return null;
  const value = (state as Record<string, unknown>)[INDEX];
  return Number.isSafeInteger(value) && (value as number) >= 0 ? value as number : null;
}

export function indexedState(state: unknown, index: number): Record<string, unknown> {
  const kept = state && typeof state === "object" && !Array.isArray(state) ? state as Record<string, unknown> : {};
  return { ...kept, [INDEX]: index };
}
