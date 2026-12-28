import { expect, it } from "vitest";
import { blocks, insertBlock } from "../src/note-text.ts";

it("keeps code literal and distinguishes open and completed tasks", () => {
  expect(blocks("## Plan\n- [ ] Read\n- [x] Edit\n```html\n<h1>Code</h1>\n- keep\n```")).toEqual([
    { kind: "heading", text: "Plan" }, { kind: "task", text: "Read" }, { kind: "done", text: "Edit" },
    { kind: "code", text: "<h1>Code</h1>\n- keep" },
  ]);
});
it("formats selected lines or inserts an empty code block with the caret inside", () => {
  expect(insertBlock("A\nB", 0, 3, "- ")).toEqual({ value: "- A\n- B", caret: 7 });
  expect(insertBlock("Intro", 5, 5, "```\n")).toEqual({ value: "Intro\n```\n\n```", caret: 10 });
});
