# 11. The suggestions beside a text are rules, and papers are asked of Crossref at a press

Accepted on 2026-12-23. The owner saw Jenni, a writing tool in which suggestions appear at the side of the text while a person writes, and asked for some of that in the wiki.

**Before.** The editor of a page showed the text and, beside it, the page as it will read. What the wiki knew about the text reached the person when they saved: a link to a page that nobody wrote was a warning of the save, and a second page on a subject was found by whoever searched later.

**Now.** Beside the text of a page there is a panel, **Suggestions**, that follows what the person writes:

*   **Could be links.** The words of the text that are the title or the file name of another document and are not a link. One press makes the link, and keeps the words as the person wrote them.
*   **Close to what you write.** The documents of the wiki that have the words that carry the subject of the paragraph where the cursor is. One press links to one, or shows a drawing inside the page.
*   **To look at again.** The places a reader would stumble on: a sentence of more than 40 words, a paragraph of more than 150, a word written twice, `TODO` left in the text, a heading that skips a level, a picture with no description, sections with no opening before them, a link to a document that nobody wrote, and a title that another page has.
*   **Papers.** Where the installation sets `SOURCES=crossref`, a search of published works. One press cites a work as a note at the foot of the page.

**Why rules and no model.** Jenni writes the next sentence, rewrites a passage and answers questions, and all of that is a language model. The wiki has none, and three reasons keep it so for this panel. A rule can be checked: the panel says "more than 40 words", and the person counts. A rule costs nothing at each pause of the person who writes, and a model costs a request. And the text of a page that is not published stays in the wiki. What a model would add is in reach by another door: an agent that has the tools of the wiki answers from it and proposes changes, and a person reviews them ([decision 3](0003-agents-propose-and-people-decide.md)).

**Why Crossref, and why at a press.** The wiki holds the documents of its people and not the papers of the world, so papers come from outside or not at all. Crossref is the index of the works that have a DOI. Its interface is public, asks for no key and no account, and its records are facts that anyone may copy. The words of a question leave the wiki, so three things hold: the installation turns it on, and it is off until then; the wiki asks only when a person presses **Search**, never while they type; and it sends the words of the question and nothing else, with no name, no address and no cookie. The screen says so beside the button. The answer is read as plain words: a title that carries markup is stripped of it before it reaches a page.

**What it costs.** No dependency. One request to another server for each search of papers, from the server of the wiki and never from the browser, so the rule that the screens load nothing from elsewhere holds. Two lists of common words, English and Portuguese, that someone keeps.

**What was left out.** Writing the next sentence, rewriting a passage, and judging whether a claim is supported: each needs a model. A way to put a suggestion aside for good: a suggestion that the person does not want stays in the list. The search by meaning is not asked for the close documents, since it would cost a request to the model at each pause. The styles of a journal: a citation has one plain form. Other indexes of papers, such as arXiv, whose works have no DOI of Crossref. Words in forms that the title does not have: "settlements" does not find the page **Settlement**.
