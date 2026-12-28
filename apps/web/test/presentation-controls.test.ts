import { describe, expect, it } from "vitest";
import { keyCommand, swipeCommand } from "../src/presentation-controls.ts";

function key(key: string, more: Partial<KeyboardEvent> = {}): KeyboardEvent {
  return {
    key,
    altKey: false,
    ctrlKey: false,
    metaKey: false,
    shiftKey: false,
    defaultPrevented: false,
    isComposing: false,
    repeat: false,
    target: null,
    ...more,
  } as KeyboardEvent;
}

const quiet = { closest: () => null } as unknown as EventTarget;
const interactive = { closest: () => ({}) } as unknown as EventTarget;
const presentationButton = {
  closest: (selector: string) => selector.startsWith(".presentation-actions") ? {} : selector.includes("button") ? {} : null,
} as unknown as EventTarget;

describe("presentation keyboard commands", () => {
  it.each([
    ["ArrowRight", "next"],
    ["ArrowDown", "next"],
    [" ", "next"],
    ["PageDown", "next"],
    ["ArrowLeft", "previous"],
    ["ArrowUp", "previous"],
    ["PageUp", "previous"],
    ["Home", "first"],
    ["End", "last"],
    ["o", "overview"],
    ["O", "overview"],
    ["f", "fullscreen"],
    ["F", "fullscreen"],
    ["Escape", "close"],
  ] as const)("maps %s to %s", (pressed, command) => {
    expect(keyCommand(key(pressed))).toBe(command);
  });

  it("leaves modified, repeated, composing and already handled keys alone", () => {
    for (const more of [
      { altKey: true },
      { ctrlKey: true },
      { metaKey: true },
      { shiftKey: true },
      { repeat: true },
      { isComposing: true },
      { defaultPrevented: true },
    ]) {
      expect(keyCommand(key("ArrowRight", more))).toBeNull();
    }
    expect(keyCommand(key("Enter"))).toBeNull();
  });

  it("does not take keys from interactive descendants except shortcuts on presentation buttons", () => {
    expect(keyCommand(key(" ", { target: interactive }))).toBeNull();
    expect(keyCommand(key("Escape", { target: interactive }))).toBeNull();
    expect(keyCommand(key("ArrowRight", { target: quiet }))).toBe("next");
    expect(keyCommand(key("ArrowRight", { target: presentationButton }))).toBe("next");
    expect(keyCommand(key("Home", { target: presentationButton }))).toBe("first");
    expect(keyCommand(key("o", { target: presentationButton }))).toBe("overview");
    expect(keyCommand(key("f", { target: presentationButton }))).toBe("fullscreen");
    expect(keyCommand(key("o", { target: quiet }))).toBe("overview");
    expect(keyCommand(key(" ", { target: presentationButton }))).toBeNull();
  });
});

describe("presentation swipe commands", () => {
  const start = { x: 200, y: 100 };

  it("maps a deliberate horizontal swipe and not a short or vertical gesture", () => {
    expect(swipeCommand(start, { x: 120, y: 108 })).toBe("next");
    expect(swipeCommand(start, { x: 280, y: 92 })).toBe("previous");
    expect(swipeCommand(start, { x: 155, y: 100 })).toBeNull();
    expect(swipeCommand(start, { x: 130, y: 155 })).toBeNull();
    expect(swipeCommand(start, { x: Number.NaN, y: 100 })).toBeNull();
  });

  it("leaves selection, horizontal scrolling and interactive content alone", () => {
    const end = { x: 100, y: 100 };
    expect(swipeCommand(start, end, { hasSelection: true })).toBeNull();
    expect(swipeCommand(start, end, { horizontalScroll: true })).toBeNull();
    expect(swipeCommand(start, end, { target: interactive })).toBeNull();
    expect(swipeCommand(start, end, { target: quiet })).toBe("next");
  });
});
