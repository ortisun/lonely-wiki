import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterAll, beforeAll, describe, expect, it, vi } from "vitest";
import { folderFiles } from "../src/folder.ts";

describe("validation on the screen", () => {
  let ui: typeof import("../src/validation.tsx");
  beforeAll(async () => {
    vi.stubGlobal("document", { documentElement: {} });
    vi.stubGlobal("navigator", { languages: ["en"] });
    ui = await import("../src/validation.tsx");
  });
  afterAll(() => vi.unstubAllGlobals());

  function render(value: string, rules: Record<string, unknown>) {
    return renderToStaticMarkup(createElement(ui.Form, null,
      createElement(ui.Field, { label: "Field", value, onChange: () => {}, ...rules })));
  }

  it("leaves the browser popup off and waits for interaction before showing errors", () => {
    const first = render("  ", { required: true });
    expect(first).toMatch(/novalidate/i);
    expect(first).toContain("data-field-error");
    expect(first).not.toContain('role="alert"');
    expect(render("", { required: true, disabled: true })).not.toContain("data-field-error");
    expect(render("", { required: true, readOnly: true })).not.toContain("data-field-error");
  });

  it("marks a wrong email or webhook and lets an optional address be empty", () => {
    expect(render("ana@.", { type: "email" })).toContain("data-field-error");
    expect(render("ana+test@example.org", { type: "email" })).not.toContain("data-field-error");
    expect(render("", { type: "email" })).not.toContain("data-field-error");
    expect(render("example.org/events", { type: "url" })).toContain("data-field-error");
    expect(render("https://example.org/events", { type: "url" })).not.toContain("data-field-error");
  });

  it("counts spaces in a password and keeps other descriptions", () => {
    const rules = { type: "password", minLength: 12, "aria-describedby": "hint" };
    expect(render("short", rules)).toContain("data-field-error");
    expect(render(" 0123456789 ", rules)).not.toContain("data-field-error");
    expect(render("short", rules)).toContain('aria-describedby="hint"');
  });
});

function file(name: string): FileSystemFileEntry {
  return { name, isFile: true, file: (read: FileCallback) => read(new File(["text"], name)) } as FileSystemFileEntry;
}

function folder(name: string, ...batches: (FileSystemEntry[] | DOMException)[]): FileSystemDirectoryEntry {
  return { name, isDirectory: true, createReader: () => ({
    readEntries: (read: FileSystemEntriesCallback, fail: ErrorCallback) => {
      const batch = batches.shift();
      if (batch instanceof DOMException) fail(batch);
      else read(batch ?? []);
    },
  }) } as FileSystemDirectoryEntry;
}

describe("a folder dropped in Import", () => {
  it("reads every batch and keeps paths relative to the chosen folder", async () => {
    const root = folder("root", [file("one.md"), file(".hidden")], [
      folder("inside", [file("two.md")]), folder(".git", [file("ignore.md")]),
    ]);
    expect((await folderFiles(root)).map((item) => item.path)).toEqual(["one.md", "inside/two.md"]);
  });

  it("refuses to prepare a partial import if reading a folder fails", async () => {
    await expect(folderFiles(folder("root", [file("one.md")], new DOMException("Read failed")))).rejects.toThrow("Read failed");
  });
});
