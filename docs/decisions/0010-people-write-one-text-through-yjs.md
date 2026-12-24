# 10. People write one text through Yjs, and a session lives in memory

Accepted on 2026-12-23. The owner asked that several people be able to edit a page at the same time, as the last item of the list of what other wikis have.

**Before.** Each person wrote alone. Two people who edited the same page learned of each other when the second one saved: the wiki joined the two versions line by line, or refused the save when both had changed the same lines, and showed what the other person had changed.

**Now.** Whoever opens the editor of a text that exists (a page, a Mermaid diagram, a story) enters the session of that document. Everyone in it sees the same text change as each one types, with the cursor of each person under their name.

*   The text of a session is a Yjs document, a structure in which two edits made at once always join to the same result in every browser, whatever order they arrive in. Each browser holds a copy, and the server holds one and passes the edits along over a WebSocket.
*   A session is in the memory of the server and nowhere else. It starts from the published revision when the first person arrives, and ends when the last one closes the editor or its tab, or a minute after the last connection dropped.
*   Saving is what it was: a person publishes or proposes a change, with a message, and the history has one more revision under their name. The wiki saves the text that the server holds, so what is published is what everyone in the session sees, and it names as base the revision that the session goes on from.
*   A version published from outside the session, by an agent or by an approved proposal, is joined at the next save by the same rule as before. The join is then written into the text of the session, for everyone.
*   The start of a session is the same bytes for the same revision. So a browser that lost its connection comes back with what was written meanwhile, and the page is not written twice. A browser whose text started from another revision is told that the session ended, and saves alone.

**Why Yjs.** It is MIT, it has no service behind it, and it has a binding for CodeMirror, the editor the wiki already has (`y-codemirror.next`). The other way, operational transformation, needs the server to order every keystroke and a client written for it. Automerge does the same as Yjs with a larger download.

**What it costs.** Four dependencies on the server (`yjs`, `y-protocols`, `lib0`, `ws`) and one more in the browser (`y-codemirror.next`), all MIT, which the editor loads when it opens. A connection stays open for each editor, so the proxy in front of the wiki has to carry WebSocket, which Caddy does without a setting. A text that nobody saved is lost when the server restarts, except for the draft that each browser keeps, as before. The sessions are in one process: two servers behind one address would each have their own, so the wiki still runs as one process. The history shows who saved, not who wrote each word.

**What was left out.** Drawings (Excalidraw, draw.io, BPMN) are still edited by one person at a time, because each has an editor of its own with its own format. A document that does not exist yet has no session. An agent does not enter a session: it proposes a change, which is joined as any version from outside. Saving by itself every few seconds was left out on purpose: a revision is something a person decided to publish, with a message, and the history stays readable.
