import { describe, expect, it } from "vitest";

import { HistoryGuard, historyIndex, indexedState } from "../src/history-guard.ts";

describe("history navigation with unsaved work", () => {
  it("returns to the origin, asks there and travels only after confirmation", () => {
    const guard = new HistoryGuard(3);
    expect(guard.pop(2, true)).toEqual({ kind: "travel", delta: 1 });
    expect(guard.pop(3, true)).toEqual({ kind: "ask" });
    expect(guard.confirm()).toEqual({ kind: "travel", delta: -1 });
    expect(guard.pop(2, false)).toEqual({ kind: "accept" });
    expect(guard.current).toBe(2);
  });

  it("stays at the origin after cancel and handles multi-entry and repeated attempts", () => {
    const guard = new HistoryGuard(5);
    expect(guard.pop(2, true)).toEqual({ kind: "travel", delta: 3 });
    expect(guard.pop(5, true)).toEqual({ kind: "ask" });
    expect(guard.pop(3, true)).toEqual({ kind: "travel", delta: 2 });
    expect(guard.pop(5, true)).toEqual({ kind: "ignore" });
    guard.cancel();
    expect(guard.current).toBe(5);
    expect(guard.pop(4, false)).toEqual({ kind: "accept" });
  });

  it("accepts same-index hash entries and advances indices only for pushes", () => {
    const guard = new HistoryGuard(4);
    expect(guard.pop(4, true)).toEqual({ kind: "accept" });
    expect(guard.navigate(true)).toBe(4);
    expect(guard.navigate(false)).toBe(5);
  });
});

it("keeps other browser history state while adding a validated route index", () => {
  const state = indexedState({ scroll: 12 }, 7);
  expect(state).toMatchObject({ scroll: 12 });
  expect(historyIndex(state)).toBe(7);
  expect(historyIndex({ __wikiRouteIndex: -1 })).toBeNull();
  expect(historyIndex(null)).toBeNull();
});
