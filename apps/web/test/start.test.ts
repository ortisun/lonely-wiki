// How the screens start over a page that the server drew, and what paper and a reader without
// scripts get from the styles.
import { readFileSync } from "node:fs";
import { join } from "node:path";

import { afterEach, describe, expect, it, vi } from "vitest";

type Hooks = typeof import("../src/hooks.ts");

/** Load the module as a browser would, over a wiki that answers each address as `answers` says. */
async function load(answers: Readonly<Record<string, { status: number; body?: unknown } | "down">>): Promise<{ hooks: Hooks; asked: string[] }> {
  const asked: string[] = [];
  vi.stubGlobal("localStorage", { getItem: () => null, setItem: () => undefined });
  vi.stubGlobal("navigator", { languages: ["en-US"] });
  vi.stubGlobal("document", { documentElement: {} });
  vi.stubGlobal("fetch", async (address: string) => {
    asked.push(address);
    const answer = answers[address] ?? { status: 404, body: { error: "Nothing." } };
    if (answer === "down") throw new TypeError("Failed to fetch");
    return new Response(JSON.stringify(answer.body ?? {}), { status: answer.status });
  });
  vi.resetModules();
  return { hooks: await import("../src/hooks.ts"), asked };
}

afterEach(() => vi.unstubAllGlobals());

describe("the answers asked for before the screens start", () => {
  it("are kept for the screen that asks the same, once", async () => {
    const { hooks, asked } = await load({ "/api/me": { status: 200, body: { name: "Visitor" } }, "/api/documents": { status: 200, body: [{ path: "Home.md" }] } });
    expect(await hooks.ahead("/me", "/documents", "/document?path=Gone.md")).toBe(true);
    expect(asked).toEqual(["/api/me", "/api/documents", "/api/document?path=Gone.md"]);
    expect(hooks.taken("/me")).toEqual({ name: "Visitor" });
    expect(hooks.taken("/me")).toBeNull();
    // What failed is not kept: its screen asks again and says what is wrong.
    expect(hooks.taken("/document?path=Gone.md")).toBeNull();
    hooks.forget();
    expect(hooks.taken("/documents")).toBeNull();
    expect(hooks.taken(null)).toBeNull();
  });

  it("say whether the wiki answered, so that a page already drawn stays when it does not", async () => {
    // A crawler that runs scripts is kept out of the API by robots.txt: for it the wiki does not answer.
    expect(await (await load({ "/api/me": "down" })).hooks.ahead("/me", "/documents")).toBe(false);
    expect(await (await load({ "/api/me": { status: 502 } })).hooks.ahead("/me")).toBe(false);
    // A wiki that closed meanwhile answers, with a no: the screens start and ask to sign in.
    expect(await (await load({ "/api/me": { status: 401, body: { error: "Sign in first." } } })).hooks.ahead("/me")).toBe(true);
  });
});

describe("the styles", () => {
  const styles = readFileSync(join(import.meta.dirname, "../src/styles.css"), "utf8");
  const block = (selector: string): string => {
    const from = styles.indexOf(`${selector} {`);
    expect([selector, from >= 0]).toEqual([selector, true]);
    return styles.slice(styles.indexOf("{", from) + 1, styles.indexOf("}", from)).replace(/\s+/g, " ").trim();
  };

  it("give the dark theme the same values before the script chooses and after", () => {
    expect(block(':root[data-theme="dark"]')).toContain("--page: #1e222a");
    expect(block(":root:not([data-theme])")).toBe(block(':root[data-theme="dark"]'));
  });

  it("keep the dark theme for a screen, so that paper is light", () => {
    const dark = styles.indexOf(':root[data-theme="dark"] {');
    const system = styles.indexOf(":root:not([data-theme]) {");
    expect(styles.slice(0, dark).trimEnd().endsWith("@media screen {")).toBe(true);
    expect(styles.slice(0, system).trimEnd().endsWith("@media screen and (prefers-color-scheme: dark) {")).toBe(true);
    const paper = styles.slice(styles.indexOf("@media print {"));
    for (const left of ["#sidebar", ".menu-button", ".toolbar", ".write", "button"]) expect(paper.slice(0, paper.indexOf("display: none !important"))).toContain(left);
    expect(paper).toContain('.prose a[href^="http"]:not(.bare)::after { content: " (" attr(href) ")"');
    expect(paper).toMatch(/\.prose pre, \.prose tr[^{]*\.figure[^{]*\{ break-inside: avoid; \}/);
  });

  it("show on paper a line in the place of what paper cannot show", () => {
    const screen = styles.slice(0, styles.indexOf("@media print {"));
    const paper = styles.slice(styles.indexOf("@media print {"));
    // On a screen the lines are not there, and on paper the story is not.
    expect(screen).toContain(".on-paper { display: none; }");
    expect(paper).toContain(".story { display: none; }");
    expect(paper).toMatch(/\.on-paper \{ display: block;/);
    // The line of draw.io is only for a page printed in the dark theme, where the frame is left out.
    expect(paper).toContain(".on-paper.from-dark { display: none; }");
    expect(paper).toContain(':root[data-theme="dark"] iframe.drawio { display: none; }');
    expect(paper).toContain(':root[data-theme="dark"] .on-paper.from-dark { display: block; }');
    // The mark of bpmn.io is no outside link of the text.
    expect(paper).toContain(".prose a.bjs-powered-by[href]:not(.bare)::after { content: none; }");
  });
});
