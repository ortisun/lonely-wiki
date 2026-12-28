import { expect, it } from "vitest";
import { documentKey } from "../src/document-keys.ts";

const press = (key: string, more: Partial<KeyboardEvent> = {}) => documentKey({ key, ...more } as KeyboardEvent);

it("keeps the reading layout, browser full screen and presentation independent", () => {
  expect(press("e")).toBe("expand");
  expect(press("F")).toBe("fullscreen");
  expect(press("p")).toBe("present");
  expect(press("Escape")).toBe("restore");
  expect(press("Enter")).toBeNull();
});
it("respects browser commands, repeat, composition, text fields and rich editors", () => {
  for (const key of ["e", "f", "p", "Escape"]) {
    for (const flag of ["defaultPrevented", "isComposing", "repeat", "ctrlKey", "metaKey", "altKey", "shiftKey"]) {
      expect(press(key, { [flag]: true })).toBeNull();
    }
    expect(press(key, { target: { isContentEditable: true } as HTMLElement })).toBeNull();
    expect(press(key, { target: { closest: () => ({}) } as unknown as HTMLElement })).toBeNull();
  }
});
