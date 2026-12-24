import { describe, expect, it } from "vitest";

import { Sources } from "../src/sources.ts";

const answer = (items: unknown[], status = 200) => new Response(JSON.stringify({ status: "ok", message: { items } }), { status, headers: { "content-type": "application/json" } });
const paper = {
  DOI: "10.1000/Example.42", type: "journal-article", title: ["Card payments &amp; the <i>cost</i> of settlement"],
  author: [{ given: "Ana", family: "Lima" }, { family: "Reis", given: "Bia C." }, { name: "The Payments Group" }],
  issued: { "date-parts": [[2021, 3, 9]] }, "container-title": ["Journal of Payments"],
};

describe("the papers that the wiki asks Crossref for", () => {
  it("asks with the words only, and says who asks without naming the wiki or its people", async () => {
    const asked: { url: URL; headers: Headers }[] = [];
    const sources = new Sources({ fetch: async (input, init) => { asked.push({ url: new URL(String(input)), headers: new Headers(init?.headers) }); return answer([paper]); } });
    await sources.search("  card settlement   cost ");
    expect(asked).toHaveLength(1);
    const [{ url, headers }] = asked as [{ url: URL; headers: Headers }];
    expect(url.origin + url.pathname).toBe("https://api.crossref.org/works");
    expect(Object.fromEntries(url.searchParams)).toEqual({ "query.bibliographic": "card settlement cost", rows: "5", select: "DOI,title,author,issued,container-title,type" });
    expect(headers.get("user-agent")).toBe("lonely-wiki");
    expect([...headers.keys()].sort()).toEqual(["accept", "user-agent"]);
  });

  it("gives each paper as plain words: no markup of the answer reaches a page", async () => {
    const sources = new Sources({ fetch: async () => answer([paper]) });
    expect(await sources.search("card settlement")).toEqual([{
      title: "Card payments & the cost of settlement", authors: ["Ana Lima", "Bia C. Reis", "The Payments Group"], year: 2021,
      where: "Journal of Payments", doi: "10.1000/Example.42", url: "https://doi.org/10.1000/Example.42", kind: "journal-article",
    }]);
  });

  it("leaves out what has no title or no identifier, and what is not shaped as a paper", async () => {
    const sources = new Sources({ fetch: async () => answer([
      { ...paper, title: [] }, { ...paper, DOI: "javascript:alert(1)" }, { ...paper, DOI: undefined }, "words", null,
      { DOI: "10.1000/b", title: ["Only a title [and](http://evil.test) a ]] mark"] },
    ]) });
    expect(await sources.search("x y")).toEqual([{ title: "Only a title and(http://evil.test) a mark", authors: [], year: null, where: "", doi: "10.1000/b", url: "https://doi.org/10.1000/b", kind: "" }]);
  });

  it("asks nothing for no words, and cuts a long question", async () => {
    let calls = 0;
    let last = "";
    const sources = new Sources({ fetch: async (input) => { calls += 1; last = new URL(String(input)).searchParams.get("query.bibliographic") ?? ""; return answer([]); } });
    expect(await sources.search("   ")).toEqual([]);
    expect(calls).toBe(0);
    await sources.search("word ".repeat(200));
    expect(last.length).toBeLessThanOrEqual(300);
  });

  it("says so when Crossref does not answer, or answers something else", async () => {
    await expect(new Sources({ fetch: async () => answer([], 503) }).search("x y")).rejects.toMatchObject({ status: 502, message: "Crossref did not answer (503). Try again in a while." });
    await expect(new Sources({ fetch: async () => { throw new Error("getaddrinfo ENOTFOUND"); } }).search("x y")).rejects.toMatchObject({ status: 502, message: "Crossref could not be reached. Try again in a while." });
    await expect(new Sources({ fetch: async () => new Response("<html>", { status: 200 }) }).search("x y")).rejects.toMatchObject({ status: 502 });
  });
});
