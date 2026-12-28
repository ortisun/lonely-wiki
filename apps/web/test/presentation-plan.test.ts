import { describe, expect, it } from "vitest";

import { planSlides } from "../src/presentation-plan.ts";

describe("the slides planned from a rendered page", () => {
  it("always gives an opening slide, including for an empty page", () => {
    expect(planSlides("Empty", "")).toEqual([
      { title: "Empty", html: "", opening: true },
    ]);
    expect(planSlides("Sectioned", '<h2 id="first">First</h2><p>Words.</p>')).toEqual([
      { title: "Sectioned", html: "", opening: true },
      { title: "First", html: "<p>Words.</p>", anchor: "first" },
    ]);
  });

  it("puts the introduction in the opening and removes section headings from their HTML", () => {
    const html = [
      '<p class="lead">An introduction with <strong>meaning</strong>.</p>',
      '<h2 id="rules">The <em>rules</em> &amp; fees</h2>',
      '<p data-place="one">First rule.</p>',
      '<h1 id="appendix">Appendix</h1>',
      "<p>Last words.</p>",
    ].join("\n");

    expect(planSlides("Payments", html)).toEqual([
      { title: "Payments", html: '<p class="lead">An introduction with <strong>meaning</strong>.</p>', opening: true },
      { title: "The rules & fees", html: '<p data-place="one">First rule.</p>', anchor: "rules" },
      { title: "Appendix", html: "<p>Last words.</p>", anchor: "appendix" },
    ]);
  });

  it("does not duplicate a page h1 that was left at the start", () => {
    const slides = planSlides("Payment cycle", '<h1 id="payment-cycle">Payment cycle</h1><p>Starts here.</p><h2 id="next">Next</h2><p>Then.</p>');

    expect(slides).toEqual([
      { title: "Payment cycle", html: "<p>Starts here.</p>", anchor: "payment-cycle", opening: true },
      { title: "Next", html: "<p>Then.</p>", anchor: "next" },
    ]);
  });

  it("keeps code, tables, formulas and diagrams as whole rendered blocks", () => {
    const blocks = [
      '<pre id="code"><code><span class="kw">if</span> (a &lt; b) return;</code></pre>',
      '<table id="fees"><thead><tr><th>Fee</th></tr></thead><tbody><tr><td>1</td></tr></tbody></table>',
      '<p id="formula"><span class="katex"><math><mi>x</mi></math><span aria-hidden="true">x</span></span></p>',
      '<div id="diagram" class="diagram mermaid-block"><svg viewBox="0 0 10 10"><path d="M0 0L10 10"/></svg></div>',
    ];
    const [opening, ...sections] = planSlides("Flow", `<h2 id="details">Details</h2>${blocks.join("\n")}`);

    expect(opening).toMatchObject({ title: "Flow", html: "", opening: true });
    expect(sections.map((slide) => slide.html).join("\n")).toBe(blocks.join("\n"));
    for (const block of blocks) expect(sections.filter((slide) => slide.html.includes(block))).toHaveLength(1);
  });

  it("uses only root headings and horizontal rules as explicit boundaries", () => {
    const html = [
      '<h2 id="one">One</h2>',
      '<div><h2 id="inside">Nested heading</h2><p>A</p><hr><p>B</p></div>',
      "<hr>",
      '<p id="after">After the break.</p>',
      '<h2 id="two">Two</h2>',
      "<blockquote><h1>Still nested</h1></blockquote>",
    ].join("\n");
    const slides = planSlides("Page", html);

    expect(slides).toHaveLength(4);
    expect(slides[1]).toEqual({
      title: "One",
      html: '<div><h2 id="inside">Nested heading</h2><p>A</p><hr><p>B</p></div>',
      anchor: "one",
    });
    expect(slides[2]).toEqual({ title: "One", html: '<p id="after">After the break.</p>', continued: true });
    expect(slides[3]).toEqual({ title: "Two", html: "<blockquote><h1>Still nested</h1></blockquote>", anchor: "two" });
  });

  it("splits a long section only between complete root blocks and makes no empty slide", () => {
    const first = `<p id="first">${"a".repeat(900)}</p>`;
    const second = `<p id="second">${"b".repeat(900)}</p>`;
    const diagram = `<div id="drawing" class="diagram">${"c".repeat(1800)}</div>`;
    const slides = planSlides("Long page", `<h2 id="long">Long section</h2>${first}${second}${diagram}<hr><hr>`);

    expect(slides[0]).toEqual({ title: "Long page", html: "", opening: true });
    expect(slides.slice(1).map((slide) => slide.html)).toEqual([first, second, diagram]);
    expect(slides.slice(1).map((slide) => slide.continued)).toEqual([undefined, true, true]);
    expect(slides.every((slide) => slide.opening || slide.html.length > 0)).toBe(true);
  });

  it("keeps an embedded picture on its own slide and anchors only the first slide of a section", () => {
    const before = `<p id="before">${"a".repeat(300)}</p>`;
    const picture = '<p class="media"><span class="embed"><a href="/w/card.png"><img class="picture" src="/raw/3" alt="card"></a></span></p>';
    const after = `<p id="after">${"b".repeat(300)}</p>`;
    const slides = planSlides("Pictures", `<h2 id="cards">Cards</h2>${before}${picture}${after}`);

    expect(slides.slice(1).map((slide) => slide.html)).toEqual([before, picture, after]);
    expect(slides[1]?.anchor).toBe("cards");
    expect(slides[2]?.anchor).toBeUndefined();
    expect(slides[3]?.anchor).toBeUndefined();
    expect(slides.slice(2).every((slide) => slide.continued)).toBe(true);
  });
});
