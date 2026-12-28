// The visual editor of a page: what is found in the text (wiki links, embeds, formulas, the
// properties at the top), what each button of the toolbar writes, and what is drawn or hidden
// for a given caret. The text is never converted: every test compares characters.
import { markdown } from "@codemirror/lang-markdown";
import { ensureSyntaxTree } from "@codemirror/language";
import { EditorSelection, EditorState, type TransactionSpec } from "@codemirror/state";
import { describe, expect, it } from "vitest";

import {
  type Inline, formatsAt, insertRule, insertTable, linkAt, removeLink, setHeading, toggleBlock, toggleCode, toggleInline, toggleTask, toggleTaskAt, writeLink,
} from "../src/visual/commands.ts";
import {
  formulaAt, formulaLine, frontMatterEnd, lineParts, linkTarget, outsideLinkText, pageGrammar, wikiLinkAt, wikiLinkText,
} from "../src/visual/marks.ts";
import { type Piece, pieces } from "../src/visual/pieces.ts";

/** A state from a text where `▮` is the caret, or `«` and `»` are around the selection. */
function stateOf(marked: string): EditorState {
  const caret = marked.indexOf("▮");
  const [from, to] = [marked.indexOf("«"), marked.indexOf("»")];
  const doc = marked.replace(/[▮«»]/g, "");
  const selection = caret >= 0 ? EditorSelection.cursor(caret) : from >= 0 ? EditorSelection.range(from, to - 1) : EditorSelection.cursor(0);
  const state = EditorState.create({ doc, selection, extensions: [markdown({ extensions: pageGrammar })] });
  ensureSyntaxTree(state, doc.length, 5000);
  return state;
}

/** The text of a state with its caret or its selection marked again. */
function marked(state: EditorState): string {
  const { from, to, empty } = state.selection.main;
  const doc = state.doc.toString();
  return empty ? `${doc.slice(0, from)}▮${doc.slice(from)}` : `${doc.slice(0, from)}«${doc.slice(from, to)}»${doc.slice(to)}`;
}

/** What a command makes of a text: the text and the selection after it, or null when it does nothing. */
function after(text: string, command: (state: EditorState) => TransactionSpec | null): string | null {
  const state = stateOf(text);
  const spec = command(state);
  if (!spec) return null;
  const next = state.update(spec).state;
  ensureSyntaxTree(next, next.doc.length, 5000);
  return marked(next);
}

/** A command applied twice, which for a format that toggles gives the text of the start. */
function twice(text: string, command: (state: EditorState) => TransactionSpec | null): string | null {
  const once = after(text, command);
  return once === null ? null : after(once, command);
}

describe("a wiki link in the text", () => {
  it("is found with its target and the words that the page shows", () => {
    expect(wikiLinkAt("[[Page]]", 0)).toEqual({ end: 8, embed: false, target: "Page", heading: "", label: "Page", words: { from: 2, to: 6 } });
    expect(wikiLinkAt("see [[Page|the words]] here", 4)).toEqual({ end: 22, embed: false, target: "Page", heading: "", label: "the words", words: { from: 11, to: 20 } });
    expect(wikiLinkAt("[[ Page | the words ]]", 0)).toMatchObject({ target: "Page", label: "the words", words: { from: 10, to: 19 } });
    expect(wikiLinkAt("[[Page#Part]]", 0)).toMatchObject({ target: "Page", heading: "Part", label: "Page", words: { from: 2, to: 6 } });
    expect(wikiLinkAt("[[#Part]]", 0)).toMatchObject({ target: "", heading: "Part", label: "Part", words: { from: 3, to: 7 } });
    expect(wikiLinkAt("[[Page|]]", 0)).toMatchObject({ target: "Page", label: "Page", words: { from: 2, to: 6 } });
    expect(wikiLinkAt("[[diagrams/Who talks to whom.excalidraw|sketch]]", 0)).toMatchObject({ target: "diagrams/Who talks to whom.excalidraw", label: "sketch" });
  });

  it("is an embed after an exclamation mark", () => {
    expect(wikiLinkAt("![[a/b.png]]", 0)).toEqual({ end: 12, embed: true, target: "a/b.png", heading: "", label: "a/b.png", words: { from: 3, to: 10 } });
  });

  it("is not found where the server finds none", () => {
    for (const text of ["[[]]", "[[ ]]", "[[a\nb]]", "[x]", "[[a]", "[[a[b]]", "[[|words]]", "![x](y)", "! [[a]]"]) expect(wikiLinkAt(text, 0), text).toBeNull();
    expect(wikiLinkAt("a [[b]]", 0)).toBeNull();
  });

  it("is written with the words only when they differ from the target", () => {
    expect(wikiLinkText("Clearing", "")).toBe("[[Clearing]]");
    expect(wikiLinkText("Clearing", "Clearing")).toBe("[[Clearing]]");
    expect(wikiLinkText("Clearing", " the end of the day ")).toBe("[[Clearing|the end of the day]]");
    expect(wikiLinkText("concepts/Clearing.md", "Clearing")).toBe("[[concepts/Clearing.md|Clearing]]");
    // A bracket or a line break would end the link, so they become spaces.
    expect(wikiLinkText("Clearing", "the [end]\nof it")).toBe("[[Clearing|the end of it]]");
  });

  it("names a page by its title when only one document has it, and by its path otherwise", () => {
    const documents = [
      { path: "concepts/Clearing.md", title: "Clearing", kind: "page" as const }, { path: "old/Clearing.md", title: "clearing", kind: "page" as const },
      { path: "concepts/Issuer.md", title: "Issuer", kind: "page" as const }, { path: "diagrams/flow.mmd", title: "Flow", kind: "mermaid" as const },
    ];
    expect(linkTarget(documents[2]!, documents)).toBe("Issuer");
    expect(linkTarget(documents[0]!, documents)).toBe("concepts/Clearing.md");
    expect(linkTarget(documents[3]!, documents)).toBe("diagrams/flow.mmd");
  });
});

describe("an outside link", () => {
  it("is written with its words and its address", () => {
    expect(outsideLinkText("the rules", "https://example.com/rules")).toBe("[the rules](https://example.com/rules)");
    expect(outsideLinkText("", "https://example.com")).toBe("[https://example.com](https://example.com)");
  });

  it("keeps the text whole when the words or the address carry what Markdown reads", () => {
    expect(outsideLinkText("a [b] c", "https://example.com/a b(c)")).toBe("[a \\[b\\] c](https://example.com/a%20b%28c%29)");
  });
});

describe("a formula in the text", () => {
  it("is found between two dollars", () => {
    expect(formulaAt("$a^2$", 0)).toEqual({ end: 5, display: false, from: 1, to: 4 });
    expect(formulaAt("with $n < 0$ pays", 5)).toEqual({ end: 12, display: false, from: 6, to: 11 });
    expect(formulaAt("$a \\$ b$", 0)).toEqual({ end: 8, display: false, from: 1, to: 7 });
    expect(formulaAt("($x$)", 1)).toMatchObject({ end: 4 });
  });

  it("is a block of its own between two pairs", () => {
    expect(formulaAt("$$a + b$$", 0)).toEqual({ end: 9, display: true, from: 2, to: 7 });
    expect(formulaAt("$$$$", 0)).toBeNull();
  });

  it("is not found where the server finds none", () => {
    // A price is not a formula: a formula does not close before a digit or a letter.
    expect(formulaAt("$5 and $10", 0)).toBeNull();
    expect(formulaAt("$a$1", 0)).toBeNull();
    expect(formulaAt("a$x$", 1)).toBeNull();
    expect(formulaAt("\\$x$", 1)).toBeNull();
    expect(formulaAt("$$", 0)).toBeNull();
    expect(formulaAt("$x", 0)).toBeNull();
    expect(formulaAt("x$", 1)).toBeNull();
  });

  it("starts a block on a line of its own", () => {
    expect(formulaLine("$$")).toBe("open");
    expect(formulaLine("$$ a + b")).toBe("open");
    expect(formulaLine("$$a + b$$")).toBe("whole");
    expect(formulaLine("$$a$$ and $$b$$")).toBeNull();
    expect(formulaLine("a $$")).toBeNull();
    expect(formulaLine("$a$")).toBeNull();
  });
});

describe("the parts of a line", () => {
  it("are its quotation, what kind of block it is, and its text", () => {
    expect(lineParts("plain")).toEqual({ indent: "", quote: "", inner: "", kind: "text", mark: "", rest: "plain" });
    expect(lineParts("## Title")).toMatchObject({ kind: "heading", level: 2, mark: "## ", rest: "Title" });
    expect(lineParts("- one")).toMatchObject({ kind: "bullets", mark: "- ", rest: "one" });
    expect(lineParts("  * two")).toMatchObject({ indent: "  ", kind: "bullets", mark: "* ", rest: "two" });
    expect(lineParts("12. twelve")).toMatchObject({ kind: "numbers", mark: "12. ", number: 12, rest: "twelve" });
    expect(lineParts("- [ ] to do")).toMatchObject({ kind: "tasks", mark: "- [ ] ", done: false, rest: "to do" });
    expect(lineParts("- [x] done")).toMatchObject({ kind: "tasks", done: true, rest: "done" });
    expect(lineParts("> > - quoted")).toMatchObject({ quote: "> > ", kind: "bullets", rest: "quoted" });
    expect(lineParts(">  1) deep")).toMatchObject({ quote: "> ", inner: " ", kind: "numbers", mark: "1) ", rest: "deep" });
  });

  it("do not take a rule, bold text or a tag for a list or a heading", () => {
    for (const text of ["---", "**bold** text", "#tag", "-word", "1.5 liters", "*emphasis*"]) expect(lineParts(text), text).toMatchObject({ kind: "text", mark: "", rest: text });
  });

  it("take a mark alone on its line", () => {
    expect(lineParts("- ")).toMatchObject({ kind: "bullets", mark: "- ", rest: "" });
    expect(lineParts("-")).toMatchObject({ kind: "bullets", mark: "-", rest: "" });
    expect(lineParts("#")).toMatchObject({ kind: "heading", level: 1, mark: "#", rest: "" });
    expect(lineParts("- [ ]")).toMatchObject({ kind: "tasks", mark: "- [ ]", rest: "" });
  });
});

describe("the properties at the top of a page", () => {
  const end = (text: string) => frontMatterEnd(stateOf(text).doc);

  it("end at the second line of three dashes", () => {
    expect(end("---\ntitle: Clearing\n---\nText")).toBe(23);
    expect(end("---\n\n---\nText")).toBe(8);
    expect(end("---  \na: 1\n--- \n")).toBe(15);
  });

  it("are not there without the closing line, or when the page starts otherwise", () => {
    expect(end("---\ntitle: Clearing\nText")).toBe(0);
    expect(end("Text\n---\na: 1\n---\n")).toBe(0);
    expect(end("----\na: 1\n---\n")).toBe(0);
    // The server reads no properties between two lines of dashes with nothing between them.
    expect(end("---\n---\nText")).toBe(0);
    expect(end("")).toBe(0);
  });
});

/** The names of the nodes that the grammar of a page finds, each with its text. */
function nodes(text: string, ...names: string[]): string[] {
  const state = stateOf(text);
  const found: string[] = [];
  ensureSyntaxTree(state, text.length, 5000)?.iterate({
    enter(node) {
      if (names.includes(node.name)) found.push(`${node.name}:${text.slice(node.from, node.to)}`);
    },
  });
  return found;
}

describe("the grammar of a page", () => {
  it("knows a wiki link, an embed and a formula", () => {
    expect(nodes("a [[Page]] and ![[x.png]] with $n < 0$", "WikiLink", "Embed", "Formula", "Link", "Image")).toEqual(["WikiLink:[[Page]]", "Embed:![[x.png]]", "Formula:$n < 0$"]);
  });

  it("leaves them out of code", () => {
    const text = "`[[Page]]` and `$x$`\n\n```\n[[Page]] $x$\n$$\ny\n$$\n```\n\n    ![[x.png]]\n";
    expect(nodes(text, "WikiLink", "Embed", "Formula", "FormulaBlock")).toEqual([]);
  });

  it("does not read a formula as emphasis", () => {
    expect(nodes("$a*b$ and $c*d$", "Formula", "Emphasis")).toEqual(["Formula:$a*b$", "Formula:$c*d$"]);
    expect(nodes("$$\nn = a_i - f_i\n$$\n\nafter", "FormulaBlock", "Emphasis")).toEqual(["FormulaBlock:$$\nn = a_i - f_i\n$$"]);
  });

  it("reads a block formula to its last line, also after a paragraph", () => {
    expect(nodes("Text\n$$\na\n$$\nmore", "FormulaBlock", "Paragraph")).toEqual(["Paragraph:Text", "FormulaBlock:$$\na\n$$", "Paragraph:more"]);
    expect(nodes("$$a + b$$\n\nmore", "FormulaBlock")).toEqual(["FormulaBlock:$$a + b$$"]);
    expect(nodes("> $$\n> a\n> $$\n\nafter", "FormulaBlock")).toEqual(["FormulaBlock:$$\n> a\n> $$"]);
  });

  it("knows a table, a task and struck text", () => {
    expect(nodes("| a | b |\n|---|---|\n| 1 | 2 |\n\n- [ ] do\n\n~~no~~", "Table", "TaskMarker", "Strikethrough")).toEqual(["Table:| a | b |\n|---|---|\n| 1 | 2 |", "TaskMarker:[ ]", "Strikethrough:~~no~~"]);
  });

  it("leaves a note at the foot as it is written", () => {
    expect(nodes("text[^why]\n\n[^why]: the note", "WikiLink", "Formula")).toEqual([]);
  });
});

describe("bold, italic, struck and code", () => {
  const bold = (state: EditorState) => toggleInline(state, "bold");
  const italic = (state: EditorState) => toggleInline(state, "italic");
  const strike = (state: EditorState) => toggleInline(state, "strike");
  const code = (state: EditorState) => toggleInline(state, "code");

  it("wrap the selection, and keep it selected", () => {
    expect(after("a «word» b", bold)).toBe("a **«word»** b");
    expect(after("a «word» b", italic)).toBe("a _«word»_ b");
    expect(after("a «word» b", strike)).toBe("a ~~«word»~~ b");
    expect(after("a «word» b", code)).toBe("a `«word»` b");
  });

  it("leave the spaces at the ends of the selection outside the marks", () => {
    expect(after("a« word »b", bold)).toBe("a **«word»** b");
    expect(after("«  »", bold)).toBeNull();
  });

  it("wrap the word at the caret, and leave the caret where it was in the word", () => {
    expect(after("a wo▮rd b", bold)).toBe("a **wo▮rd** b");
    expect(after("a ▮word b", italic)).toBe("a _▮word_ b");
    expect(after("a word▮ b", strike)).toBe("a ~~word▮~~ b");
  });

  it("write the marks with the caret between them when there is no word", () => {
    expect(after("a ▮ b", bold)).toBe("a **▮** b");
    expect(after("▮", italic)).toBe("_▮_");
    expect(after("a ▮ b", code)).toBe("a `▮` b");
  });

  it("are removed when applied again", () => {
    for (const kind of ["bold", "italic", "strike", "code"] as Inline[]) {
      const command = (state: EditorState) => toggleInline(state, kind);
      expect(twice("a «word» b", command), kind).toBe("a «word» b");
      expect(twice("a wo▮rd b", command), kind).toBe("a wo▮rd b");
      expect(twice("a ▮ b", command), kind).toBe("a ▮ b");
    }
  });

  it("are removed from anywhere inside, also when the marks are selected with the words", () => {
    expect(after("a **bo▮ld text** b", bold)).toBe("a bo▮ld text b");
    expect(after("a «**bold**» b", bold)).toBe("a «bold» b");
    expect(after("a *it▮alic* b", italic)).toBe("a it▮alic b");
    expect(after("a **bold _it▮alic_** b", italic)).toBe("a **bold it▮alic** b");
    expect(after("a **bold _it▮alic_** b", bold)).toBe("a bold _it▮alic_ b");
  });

  it("end at the caret that stands right before the closing mark, so that the next words are plain", () => {
    expect(after("a **bold▮** b", bold)).toBe("a **bold**▮ b");
    expect(after("a _it_ and `code▮` b", code)).toBe("a _it_ and `code`▮ b");
    expect(after("a **▮** b", bold)).toBe("a ▮ b");
    expect(after("a **«bold»** b", bold)).toBe("a «bold» b");
  });

  it("use an asterisk for italic inside a word, where an underscore says nothing", () => {
    expect(after("un«believ»able", italic)).toBe("un*«believ»*able");
  });

  it("format each line of a selection of several, after the mark of its block", () => {
    expect(after("«- one\n- two\n\n> three»", bold)).toBe("- **«one**\n- **two**\n\n> **three»**");
    expect(after("- **«one**\n- **two**\n\n> **three»**", bold)).toBe("- «one\n- two\n\n> three»");
    expect(after("# «Title\ntext»", italic)).toBe("# _«Title_\n_text»_");
  });

  it("do nothing inside a block of code, a formula or the properties", () => {
    expect(after("```\nco▮de\n```", bold)).toBeNull();
    expect(after("$$\na▮\n$$", italic)).toBeNull();
    expect(after("---\ntitle: a▮\n---\n", bold)).toBeNull();
    expect(after("a $x▮ + y$ b", bold)).toBeNull();
  });
});

describe("the button of code", () => {
  it("marks words in a line as code", () => {
    expect(after("a «word» b", toggleCode)).toBe("a `«word»` b");
    expect(after("a `wo▮rd` b", toggleCode)).toBe("a wo▮rd b");
  });

  it("starts a block on an empty line", () => {
    expect(after("text\n\n▮", toggleCode)).toBe("text\n\n```\n▮\n```");
    expect(after("text\n\n▮\n\nmore", toggleCode)).toBe("text\n\n```\n▮\n```\n\nmore");
  });

  it("puts whole lines in a block, and takes them out again", () => {
    expect(after("a\n«one\ntwo»\nb", toggleCode)).toBe("a\n```\n«one\ntwo»\n```\nb");
    expect(after("a\n```\none\ntw▮o\n```\nb", toggleCode)).toBe("a\none\ntw▮o\nb");
    expect(twice("a\n«one\ntwo»\nb", toggleCode)).toBe("a\n«one\ntwo»\nb");
    expect(after("```js\nco▮de", toggleCode)).toBe("co▮de");
  });
});

describe("headings", () => {
  const heading = (level: 0 | 1 | 2 | 3) => (state: EditorState) => setHeading(state, level);

  it("are set on the line of the caret", () => {
    expect(after("Ti▮tle", heading(1))).toBe("# Ti▮tle");
    expect(after("# Ti▮tle", heading(3))).toBe("### Ti▮tle");
    expect(after("### Ti▮tle", heading(0))).toBe("Ti▮tle");
    expect(after("▮", heading(2))).toBe("## ▮");
    expect(after("▮Title", heading(2))).toBe("## ▮Title");
  });

  it("take the place of the mark of a list, and stay inside a quotation", () => {
    expect(after("- an it▮em", heading(2))).toBe("## an it▮em");
    expect(after("  1. an it▮em", heading(1))).toBe("# an it▮em");
    expect(after("> quo▮ted", heading(2))).toBe("> ## quo▮ted");
  });

  it("are set on every line of the selection that has text", () => {
    expect(after("«one\n\ntwo»", heading(2))).toBe("## «one\n\n## two»");
  });

  it("change nothing when the line is already so", () => {
    expect(after("## Ti▮tle", heading(2))).toBeNull();
    expect(after("Ti▮tle", heading(0))).toBeNull();
    // "Text" takes a heading away. A list is taken away by its own button.
    expect(after("- [x] do▮ne", heading(0))).toBeNull();
  });
});

describe("lists and quotations", () => {
  const bullets = (state: EditorState) => toggleBlock(state, "bullets");
  const numbers = (state: EditorState) => toggleBlock(state, "numbers");
  const tasks = (state: EditorState) => toggleBlock(state, "tasks");
  const quote = (state: EditorState) => toggleBlock(state, "quote");

  it("mark the line of the caret, and an empty line too", () => {
    expect(after("on▮e", bullets)).toBe("- on▮e");
    expect(after("on▮e", numbers)).toBe("1. on▮e");
    expect(after("on▮e", tasks)).toBe("- [ ] on▮e");
    expect(after("on▮e", quote)).toBe("> on▮e");
    expect(after("▮", bullets)).toBe("- ▮");
    expect(after("▮", quote)).toBe("> ▮");
  });

  it("mark every line of the selection that has text, and count a numbered list", () => {
    expect(after("«one\ntwo\n\nthree»", bullets)).toBe("- «one\n- two\n\n- three»");
    expect(after("«one\ntwo\nthree»", numbers)).toBe("1. «one\n2. two\n3. three»");
    expect(after("1. zero\n«one\ntwo»", numbers)).toBe("1. zero\n2. «one\n3. two»");
  });

  it("are removed when applied again", () => {
    for (const command of [bullets, numbers, tasks, quote]) {
      expect(twice("on▮e", command)).toBe("on▮e");
      expect(twice("«one\ntwo»", command)).toBe("«one\ntwo»");
    }
  });

  it("change one kind of list into another, and keep where the item is", () => {
    expect(after("- on▮e", numbers)).toBe("1. on▮e");
    expect(after("1. on▮e", tasks)).toBe("- [ ] on▮e");
    expect(after("- [x] on▮e", bullets)).toBe("- on▮e");
    expect(after("  - on▮e", tasks)).toBe("  - [ ] on▮e");
    expect(after("## on▮e", bullets)).toBe("- on▮e");
    expect(after("> - on▮e", numbers)).toBe("> 1. on▮e");
  });

  it("mark the lines that are not yet so when only some are", () => {
    expect(after("«- one\ntwo»", bullets)).toBe("«- one\n- two»");
  });

  it("quote every line between the first and the last, so that the quotation is one", () => {
    expect(after("«one\n\ntwo»", quote)).toBe("> «one\n>\n> two»");
    expect(after("> «one\n>\n> two»", quote)).toBe("«one\n\ntwo»");
    expect(after("> > de▮ep", quote)).toBe("> de▮ep");
    expect(after("- on▮e", quote)).toBe("> - on▮e");
  });

  it("do nothing inside a block of code", () => {
    expect(after("```\n- co▮de\n```", bullets)).toBeNull();
    expect(after("```\nco▮de\n```", quote)).toBeNull();
  });
});

describe("a task", () => {
  it("is checked and cleared from its line", () => {
    expect(after("- [ ] to ▮do", toggleTask)).toBe("- [x] to ▮do");
    expect(after("- [x] to ▮do", toggleTask)).toBe("- [ ] to ▮do");
    expect(after("- [X] to ▮do", toggleTask)).toBe("- [ ] to ▮do");
    expect(after("> 1. [ ] to ▮do", toggleTask)).toBe("> 1. [x] to ▮do");
    expect(after("- not a ▮task", toggleTask)).toBeNull();
  });

  it("is checked on every line of the selection", () => {
    expect(after("«- [ ] one\n- [x] two\ntext\n- [ ] three»", toggleTask)).toBe("«- [x] one\n- [ ] two\ntext\n- [x] three»");
  });

  it("is checked by its box, wherever the caret is", () => {
    const state = stateOf("▮text\n\n- [ ] one\n- [x] two");
    expect(marked(state.update(toggleTaskAt(state, 8) ?? {}).state)).toBe("▮text\n\n- [x] one\n- [x] two");
    expect(marked(state.update(toggleTaskAt(state, 18) ?? {}).state)).toBe("▮text\n\n- [ ] one\n- [ ] two");
    expect(toggleTaskAt(state, 0)).toBeNull();
  });
});

describe("a rule and a table", () => {
  it("go on lines of their own, with the caret after the rule", () => {
    expect(after("▮", insertRule)).toBe("---\n▮");
    expect(after("text▮", insertRule)).toBe("text\n\n---\n▮");
    expect(after("te▮xt\nmore", insertRule)).toBe("text\n\n---\n▮\nmore");
    expect(after("text\n▮\nmore", insertRule)).toBe("text\n\n---\n▮\nmore");
    expect(after("text\n\n▮\n\nmore", insertRule)).toBe("text\n\n---\n▮\nmore");
  });

  it("never turn the line above into a heading", () => {
    expect(nodes(after("text\n▮", insertRule)?.replace("▮", "") ?? "", "SetextHeading2", "HorizontalRule")).toEqual(["HorizontalRule:---"]);
  });

  const table = (state: EditorState) => insertTable(state, ["Column 1", "Column 2"]);

  it("insert a table of two columns with a header row, and select its first words", () => {
    expect(after("▮", table)).toBe("| «Column 1» | Column 2 |\n| --- | --- |\n|  |  |\n|  |  |\n");
    expect(after("text▮\nmore", table)).toBe("text\n\n| «Column 1» | Column 2 |\n| --- | --- |\n|  |  |\n|  |  |\n\nmore");
  });

  it("insert a table that the grammar reads as one", () => {
    const text = after("text▮\nmore", table)?.replace(/[«»]/g, "") ?? "";
    expect(nodes(text, "Table", "TableHeader", "TableRow").map((node) => node.split(":")[0])).toEqual(["Table", "TableHeader", "TableRow", "TableRow"]);
    expect(nodes(text, "Paragraph")).toEqual(["Paragraph:text", "Paragraph:more"]);
  });

  it("go after the properties when the caret is inside them", () => {
    expect(after("---\ntit▮le: a\n---\ntext", insertRule)).toBe("---\ntitle: a\n---\ntext\n\n---\n▮");
  });
});

describe("a link", () => {
  it("is read where the caret is", () => {
    expect(linkAt(stateOf("see [[Page|the wo▮rds]] here"))).toEqual({ from: 4, to: 22, words: "the words", target: "Page" });
    expect(linkAt(stateOf("see [[Pa▮ge]] here"))).toEqual({ from: 4, to: 12, words: "Page", target: "Page" });
    expect(linkAt(stateOf("see [the ru▮les](https://example.com/a) here"))).toEqual({ from: 4, to: 38, words: "the rules", address: "https://example.com/a" });
    expect(linkAt(stateOf("see «[[Page]]» here"))).toMatchObject({ target: "Page" });
    expect(linkAt(stateOf("se▮e [[Page]] here"))).toBeNull();
    expect(linkAt(stateOf("![[pic▮ture.png]]"))).toBeNull();
    expect(linkAt(stateOf("text[^no▮te]"))).toBeNull();
  });

  it("is written over the selection, with the caret after it", () => {
    expect(after("see «this» here", (state) => writeLink(state, { words: "this", target: "Clearing" }))).toBe("see [[Clearing|this]]▮ here");
    expect(after("see ▮here", (state) => writeLink(state, { words: "", target: "Clearing" }))).toBe("see [[Clearing]]▮here");
    expect(after("see «this» here", (state) => writeLink(state, { words: "this", address: "https://example.com" }))).toBe("see [this](https://example.com)▮ here");
  });

  it("is written over the link where the caret is", () => {
    expect(after("see [[Pa▮ge]] here", (state) => writeLink(state, { words: "the page", target: "Other" }))).toBe("see [[Other|the page]]▮ here");
    expect(after("see [a▮](https://a.example) here", (state) => writeLink(state, { words: "b", address: "https://b.example" }))).toBe("see [b](https://b.example)▮ here");
  });

  it("is removed, and its words stay", () => {
    expect(after("see [[Page|the wo▮rds]] here", removeLink)).toBe("see the words▮ here");
    expect(after("see [[Pa▮ge]] here", removeLink)).toBe("see Page▮ here");
    expect(after("see [the ru▮les](https://example.com/a) here", removeLink)).toBe("see the rules▮ here");
    expect(after("se▮e here", removeLink)).toBeNull();
  });
});

describe("what the toolbar shows as pressed", () => {
  const formats = (text: string) => formatsAt(stateOf(text));

  it("is the format of the words at the caret", () => {
    expect(formats("a **bo▮ld** b")).toMatchObject({ bold: true, italic: false, strike: false, code: false, link: false, plain: false });
    expect(formats("a **bold _it▮alic_** b")).toMatchObject({ bold: true, italic: true });
    expect(formats("a ~~go▮ne~~ `code`")).toMatchObject({ strike: true, code: false });
    expect(formats("a `co▮de` b")).toMatchObject({ code: true });
    expect(formats("see [[Pa▮ge]]")).toMatchObject({ link: true });
    expect(formats("a **bold**▮ b")).toMatchObject({ bold: true });
    expect(formats("a **bold** ▮b")).toMatchObject({ bold: false });
  });

  it("is the kind of block of the line", () => {
    expect(formats("te▮xt")).toMatchObject({ heading: 0, bullets: false, numbers: false, tasks: false, quote: false });
    expect(formats("## Ti▮tle")).toMatchObject({ heading: 2 });
    expect(formats("- on▮e")).toMatchObject({ bullets: true, tasks: false });
    expect(formats("3. on▮e")).toMatchObject({ numbers: true });
    expect(formats("- [ ] on▮e")).toMatchObject({ tasks: true, bullets: false });
    expect(formats("> - on▮e")).toMatchObject({ quote: true, bullets: true });
  });

  it("is code alone inside a block of code, and nothing inside a formula or the properties", () => {
    expect(formats("```\n- co▮de\n```")).toMatchObject({ code: true, plain: true, bullets: false });
    expect(formats("$$\n# a▮\n$$")).toMatchObject({ plain: true, heading: 0, code: false });
    expect(formats("---\ntitle: a▮\n---\n")).toMatchObject({ plain: true });
  });
});

/** What a person sees of a text with the caret at `▮`: what is hidden is gone, and what is drawn has its name between braces. */
function shown(text: string, figures: (target: string) => { kind: string } | null = () => null): string {
  const state = stateOf(text);
  const doc = state.doc.toString();
  const drawn = pieces(state, figures as never).filter((piece) => piece.kind === "hide" || piece.kind === "widget" || piece.kind === "after").sort((a, b) => a.from - b.from || a.to - b.to);
  let said = "";
  let at = 0;
  for (const piece of drawn) {
    if (piece.from < at) throw new Error(`Two pieces cover ${piece.from}`);
    said += doc.slice(at, piece.from);
    if (piece.kind !== "hide") said += `{${piece.widget.type}}`;
    at = piece.to;
  }
  return said + doc.slice(at);
}

/** The classes that the lines and the words of a text get. */
function classes(text: string, kind: "line" | "mark"): string[] {
  const state = stateOf(text);
  return pieces(state, () => null).filter((piece): piece is Extract<Piece, { kind: "line" | "mark" }> => piece.kind === kind)
    .map((piece) => `${piece.name}:${kind === "line" ? state.doc.lineAt(piece.from).text : state.sliceDoc(piece.from, piece.to)}`);
}

describe("what the visual mode shows", () => {
  it("hides the marks of bold, italic, struck text and code", () => {
    expect(shown("▮\n\na **bold** and _italic_ and ~~gone~~ and `code` word")).toBe("\n\na bold and italic and gone and code word");
  });

  it("shows the marks of the words where the caret is, and of nothing else", () => {
    expect(shown("a **bo▮ld** and _italic_")).toBe("a **bold** and italic");
    expect(shown("a **bold**▮ and _italic_")).toBe("a **bold** and italic");
    expect(shown("a ▮**bold** and _italic_")).toBe("a **bold** and italic");
    expect(shown("a **bold** ▮and _italic_")).toBe("a bold and italic");
    expect(shown("a **bold _bo▮th_** end")).toBe("a **bold _both_** end");
    expect(shown("a **bo▮ld _both_** end")).toBe("a **bold both** end");
  });

  it("shows the marks of everything that the selection touches", () => {
    expect(shown("a **bo«ld** and _ita»lic_ and `code`")).toBe("a **bold** and _italic_ and code");
  });

  it("shows a link as its words", () => {
    expect(shown("▮\n\nsee [the rules](https://example.com/rules) and [[Clearing]] and [[Clearing|the end of the day]] and [[Clearing#Part]]"))
      .toBe("\n\nsee the rules and Clearing and the end of the day and Clearing");
    expect(shown("see [the ru▮les](https://example.com/rules) and [[Clearing]]")).toBe("see [the rules](https://example.com/rules) and Clearing");
    expect(shown("see [the rules](https://example.com/rules) and [[Clea▮ring|the end]]")).toBe("see the rules and [[Clearing|the end]]");
    expect(classes("▮\n\nsee [the rules](https://example.com/rules) and [[Clearing|the end]]", "mark").filter((one) => one.startsWith("link:"))).toEqual(["link:the rules", "link:the end"]);
  });

  it("leaves a note at the foot as it is written", () => {
    expect(shown("▮\n\ntext[^why]\n\n[^why]: the note")).toBe("\n\ntext[^why]\n\n[^why]: the note");
  });

  it("draws a heading without its marks until the caret is on its line", () => {
    expect(shown("▮\n# Title\n\n## Part ##")).toBe("\nTitle\n\nPart");
    expect(shown("# Ti▮tle\n\n## Part")).toBe("# Title\n\nPart");
    expect(classes("▮\n# Title\n\n### Part", "line")).toEqual(["h1:# Title", "h3:### Part"]);
  });

  it("draws a quotation with its bar and without its marks", () => {
    expect(shown("▮\n> one\n> two")).toBe("\none\ntwo");
    expect(shown("> on▮e\n> two")).toBe("> one\ntwo");
    expect(classes("▮\n> one\n> two", "line")).toEqual(["quote:> one", "quote:> two"]);
  });

  it("draws a task as a box until the caret is on its mark", () => {
    expect(shown("▮\n- [ ] one\n- [x] two")).toBe("\n- {check} one\n- {check} two");
    expect(shown("- [ ] on▮e")).toBe("- {check} one");
    expect(shown("- [▮ ] one")).toBe("- [ ] one");
    expect(classes("▮\n- [ ] one\n- two\n1. three", "line")).toEqual(["task:- [ ] one", "item:- two", "item:1. three"]);
  });

  it("draws a rule, and shows its dashes when the caret is on it", () => {
    expect(shown("▮text\n\n---\n\nmore")).toBe("text\n\n{rule}\n\nmore");
    expect(shown("text\n\n--▮-\n\nmore")).toBe("text\n\n---\n\nmore");
  });

  it("keeps a block of code as it is written, on its ground", () => {
    expect(shown("▮\n```js\nconst a = **1**;\n```")).toBe("\n```js\nconst a = **1**;\n```");
    expect(classes("▮\n```js\na\n```", "line")).toEqual(["code first:```js", "code:a", "code last:```"]);
  });

  it("draws a table, and shows its source when the caret enters it", () => {
    const table = "| a | b |\n|---|---|\n| 1 | 2 |";
    expect(shown(`▮text\n\n${table}\n\nmore`)).toBe("text\n\n{table}\n\nmore");
    expect(shown(`text\n\n| a ▮| b |\n|---|---|\n| 1 | 2 |\n\nmore`)).toBe(`text\n\n${table}\n\nmore`);
    expect(shown(`text\n▮\n${table}\n\nmore`)).toBe("text\n\n{table}\n\nmore");
    expect(shown(`text\n\n${table}▮\n\nmore`)).toBe(`text\n\n${table}\n\nmore`);
    expect(shown(`▮text\n\n> ${table.replaceAll("\n", "\n> ")}`)).toBe("text\n\n| a | b |\n|---|---|\n| 1 | 2 |");
  });

  it("draws a formula, and shows its source when the caret enters it", () => {
    expect(shown("▮a bank with $n < 0$ pays")).toBe("a bank with {formula} pays");
    expect(shown("a bank with $n <▮ 0$ pays")).toBe("a bank with $n < 0$ pays");
    expect(shown("▮text\n\n$$\nn = a_i\n$$\n\nmore")).toBe("text\n\n{formula}\n\nmore");
    expect(shown("text\n\n$$\nn =▮ a_i\n$$\n\nmore")).toBe("text\n\n$$\nn = a_i\n$$\n\nmore");
  });

  it("draws what is embedded under its line, and hides the line until the caret is in it", () => {
    const figures = (target: string) => (target === "pic.png" ? { kind: "image" } : null);
    expect(shown("▮text\n\n![[pic.png]]\n\nmore", figures)).toBe("text\n\n{figure}\n\nmore");
    expect(shown("text\n\n![[pic▮.png]]\n\nmore", figures)).toBe("text\n\n![[pic.png]]{figure}\n\nmore");
    expect(shown("▮text\n\n![[nothing.png]]", figures)).toBe("text\n\n{figure}");
  });

  it("draws a diagram written in the page as its figure, and never as its source", () => {
    const sketch = "```excalidraw\n{\"elements\": []}\n```";
    expect(shown(`▮text\n\n${sketch}\n\nmore`)).toBe("text\n\n{diagram}\n\nmore");
    // The caret inside the block, or a selection over it, shows no source either.
    expect(shown(`text\n\n\`\`\`excalidraw\n{"ele▮ments": []}\n\`\`\`\n\nmore`)).toBe("text\n\n{diagram}\n\nmore");
    expect(shown(`«text\n\n${sketch}\n\nmore»`)).toBe("text\n\n{diagram}\n\nmore");
    // Every kind of diagram, with a fence of tildes, a longer fence, and at the end of the page without its last fence.
    expect(shown("▮```mermaid\ngraph TD\n```\n\n~~~bpmn\n<x/>\n~~~\n\n````lonely-chart\ntext: |\n  ```\n````\n\n```drawio\n<mxfile/>")).toBe("{diagram}\n\n{diagram}\n\n{diagram}\n\n{diagram}");
    // The properties, a list, a quotation and a block named otherwise keep their code.
    for (const code of ["- item\n\n  ```bpmn\n  <x/>\n  ```", "> ```bpmn\n> <x/>\n> ```", "```lcl\nlcl: 1.0\n```", "```js\nlet a;\n```", " ```bpmn\n<x/>\n```"]) {
      expect(shown(`▮text\n\n${code}`)).not.toContain("{diagram}");
    }
    const drawn = pieces(stateOf(`▮text\n\n${sketch}\n`), () => null).filter((piece) => piece.kind === "widget");
    expect(drawn).toEqual([{ kind: "widget", from: 6, to: 6 + sketch.length, block: true, widget: { type: "diagram", kind: "excalidraw", content: "{\"elements\": []}\n" } }]);
    // No line of a diagram is dressed as code.
    expect(classes(`▮text\n\n${sketch}`, "line")).toEqual([]);
  });

  it("leaves the properties at the top as they are written, as a quiet block", () => {
    const text = "---\ntitle: **Clearing**\npart-of: \"[[Home]]\"\n---\n# Title";
    expect(shown(`${text}▮`)).toBe(text);
    expect(shown(`${text}\n\n▮`)).toBe("---\ntitle: **Clearing**\npart-of: \"[[Home]]\"\n---\nTitle\n\n");
    expect(classes(`${text}\n\n▮`, "line")).toEqual(["front first:---", "front:title: **Clearing**", "front:part-of: \"[[Home]]\"", "front last:---", "h1:# Title"]);
  });

  it("never hides or changes a character of the text itself", () => {
    const text = "---\ntitle: a\n---\n# Title\n\n**bold** [[Page|words]] $x$\n\n- [ ] task\n\n| a |\n|---|\n| 1 |\n\n![[pic.png]]\n";
    const state = stateOf(`${text}▮`);
    pieces(state, () => null);
    expect(state.doc.toString()).toBe(text);
  });
});
