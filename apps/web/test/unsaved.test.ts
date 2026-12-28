import { beforeEach, expect, it, vi } from "vitest";

import { hasUnsaved, listenUnsaved, setUnsaved } from "../src/unsaved.ts";

beforeEach(() => setUnsaved(false));

it("notifies open surfaces only when the unsaved state changes", () => {
  const changed = vi.fn();
  const stop = listenUnsaved(changed);

  setUnsaved(true);
  setUnsaved(true);
  expect(hasUnsaved()).toBe(true);
  expect(changed).toHaveBeenCalledTimes(1);

  setUnsaved(false);
  expect(changed).toHaveBeenCalledTimes(2);
  stop();
  setUnsaved(true);
  expect(changed).toHaveBeenCalledTimes(2);
});
