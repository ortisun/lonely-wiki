# 9. The visual editor is a view of the same Markdown

Accepted on 2026-12-23. The owner asked for a visual editor, so that someone who knows no Markdown writes a page as it reads.

**Before.** A page was written as Markdown in a CodeMirror editor, with the page drawn beside it. Whoever did not know the marks had to learn them, and nothing in the editor wrote them.

**Now.** The editor of a page has two modes over one text. **Visual** draws the Markdown where it is written, and **Markdown** shows it as it is saved. A toolbar writes the marks in both.

*   The text of the editor is the Markdown that is saved, in both modes. The visual mode decorates it: it hides a mark while the caret is away, and draws a box, a rule, a table, a formula or a figure in the place of some characters. It never rewrites what a person did not touch.
*   There is no second model of the document and no conversion there and back. An editor with a model of its own (ProseMirror, Tiptap, Milkdown, Lexical, CKEditor) reads the Markdown into its model and writes it out again, and what its model does not know comes out changed: a `[[link]]`, an `![[embed]]`, the properties at the top, a formula, a note at the foot. The text is what the wiki versions, compares, merges, exports and gives to agents, so a page that was only opened would show a change that nobody made.
*   One text serves several people. A text that several people write at once ([decision 10](0010-people-write-one-text-through-yjs.md)) is one CodeMirror document, and both modes show it: one person writes in Visual while another writes the Markdown. Two models would need two ways of merging.
*   The mode is one compartment of the same editor, so the caret and the history of undo cross the switch.
*   Nothing large is added. The four packages that became direct dependencies were already installed with CodeMirror: `@codemirror/language` 6.13.1, `@lezer/markdown` 1.8.3, `@lezer/common` 1.5.7 and `@lezer/highlight` 1.2.5, all under the MIT license.

**What it costs.** A table and a formula are edited as their source: the drawing gives way to the text when the caret enters, and comes back when it leaves. There are no handles to drag a column and no buttons to add a row. A mark appears when the caret reaches it, so the line moves a little under the caret. What the visual mode does not know how to draw stays as source, where a model of its own would refuse it or lose it. The whole page is decorated again at each key, which took 4.5 ms for a page of 173,500 characters.

**What was left out.** Editing a table cell by cell, with keys that go from one cell to the next, was left out: it needs the caret inside a drawing, which is the part of an editor with a model that costs the most. Coloring code while it is edited and drawing a Mermaid block in the text were left out, since the preview does both. Marking a link that finds no page was left out, because the browser does not know every old path that still finds one. A visual mode for comments was left out: a comment is a few lines.
