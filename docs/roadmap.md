# Roadmap

## Built

Stories that play inside a page, in the embedded player of lonely-chart, and tell any drawing of the wiki; pages, six kinds of diagram and image, and attachments such as PDF and spreadsheets, with versions, comparison and restoring, each diagram edited over the page that shows it; Mermaid diagrams of every kind; a diagram of any kind written in the text of a page, drawn and edited there, as well as in a document of its own; colored code, formulas, notes at the foot and tasks in a page; a visual editor of a page, with a toolbar, over the same Markdown; suggestions beside the text of a page while it is written: the words that could be links, the documents close to the paragraph, the places a reader would stumble on, and papers of Crossref to cite, where the installation asks for them; who created each document and who edited it last; proposals and review, joined with what changed meanwhile; links, typed relations, links back, the graph and upkeep; search in Portuguese and English, and by meaning with a model of your own; access for people with a password or an identity provider, and for agents by token; a second factor for whoever signs in with a password, with an authenticator app and recovery codes; reading without signing in, when the owner allows it; public pages that a search engine and a browser without scripts read, with `robots.txt`, a sitemap and a feed of the last changes; every document on paper or as a PDF, from the print dialog of the browser; folders closed to everyone but some; folders and single pages closed to everyone but some, folders that everyone reads and only some change, and groups of people and agents that those rules name; comments; following a document, a folder or the whole wiki, with notices in the wiki and by email; an address by email for a new person and for a forgotten password; highlights with notes, private to each person, with the passages that several people highlighted underlined for all; comments on a passage, and mentions; a day by which a page is read again, with the late ones in the upkeep; how many times each document was opened, never by whom; webhooks, signed, for other programs; a name, a logo and a menu of links that the owner gives the wiki, favorites for each person, and templates for new documents in the folder `templates/`; the bytes of images and files in a bucket of S3, R2 or a service like them, when the installation names one; export, import and a mirror in git; the tools for agents, with a kit of four skills for Claude Code; the installation on a server, with HTTPS and backups; the screens in English and in Brazilian Portuguese, chosen by the browser and changed by each person; a page, a Mermaid diagram and a story written by several people at the same time, each with a cursor under their name, and saved as a change by whoever saves.

## In progress

The server is being written again in Rust, so that the wiki holds less memory, starts faster and answers on every processor ([decision 12](decisions/0012-the-server-is-written-in-rust.md)). The foundation is built: the rules that read a document, the database with the same migrations, the people and their rights, and what stands in front of every address. So are the documents with their history, what each person may see of them, the modules that speak to other servers, the notices and the email. So is the drawing of a page: its Markdown is read in Rust, and its formulas, the colors of its code and the check of a Mermaid diagram run in an interpreter of JavaScript inside the server, with no Node ([decision 13](decisions/0013-three-libraries-run-in-an-interpreter-inside-the-server.md)). The other modules are still to port, and [the server in Rust](server-in-rust.md) lists them in the order they go. Until the Rust server passes the same tests, the Node server runs the wiki and everything under **Built** is the Node server's.

## Next

Nothing is promised. What use shows comes next: the first weeks with real pages decide it.

## Known limits

*   After each publication every link is resolved again. That is simple and correct, and will need an index at some tens of thousands of documents.
*   Search shows documents that have all the words, not some of them.
*   Nobody is told when the day of review of a page passes: the page says it, and the upkeep lists it.
*   The count of openings does not tell one visitor from another, and a restart of the server lets a person count again within the half hour.
*   A highlight is in the text of a page, not in a diagram, and selecting the words needs a pointer, a finger or the caret of the browser.
*   A mention needs the whole name of the person, and tells people only: an agent is not told.
*   An image or a file has at most 6 MiB, which is 8 MiB with its encoding. A larger one is refused.
*   A file is downloaded, not opened: the wiki shows no PDF and no spreadsheet inside a page.
*   In the visual editor a table and a formula are edited as their source: the drawing gives way to the text when the caret enters. A table has no buttons to add a row or a column.
*   The visual editor leaves as written what it does not draw: a note at the foot, an image written as `![words](address)`, HTML, and a table inside a quotation or a list. Code is not colored while it is edited, and a diagram or a story embedded in the page is a card with its name. **Preview** draws all of them. A diagram written in the page itself is drawn.
*   In the visual editor the cursor of another person is not seen while it is inside something drawn in the place of its source: a table, a formula, or a mark that is hidden.
*   A link in the visual editor is not followed, and one that finds no page is not marked. The problems of the page are listed when it is saved.
*   The visual editor draws again the whole page at each key. It took 1.1 ms for a page of 35,000 characters and 4.5 ms for one of 173,500, measured in the tests. It was not tried in a browser with a page larger than the examples.
*   The visual editor was used with a keyboard and a pointer in a desktop browser at two sizes. It was not tried with a touch keyboard on a real phone, with a screen reader, or with an input method for Chinese, Japanese or Korean.
*   The search by meaning was tested with a stand-in for the model, and the sign-in with a stand-in for the provider. Neither was tried with a real service yet.
*   The email was tested against a stand-in for the server of email, on the same machine. It was not tried with a real one yet.
*   A rule of access limits who reads or who changes. It gives no role: there is no way to let a reader edit one folder only, other than the folders where a proposer publishes alone.
*   A group is made by the owner in **Access**. It does not come from the groups of an identity provider.
*   The owner cannot ask a second factor of everyone. Each person turns on their own, and **Access** shows who did.
*   The second factor was tested with codes computed from the key that the screen shows, and with the QR code read from the screen by a program. It was not tried with an authenticator app on a phone yet.
*   The count of wrong passwords and wrong codes is in the memory of the server, so it starts again when the server does.
*   An agent is told nothing: it reads the wiki when it is asked to, and `recent_changes` with `since` gives it what is new.
*   The suggestions are rules, and no model reads the text: the wiki does not write the next sentence, rewrite a passage, or judge whether a claim is supported. A word in a form that a title does not have, such as a plural, is not found as a mention. A suggestion cannot be put aside: it stays in the list until the text changes.
*   Papers come from Crossref only, so a work without a DOI of Crossref, as most of arXiv, is not found. A citation has one plain form, not the style of a journal.
*   The kit was run with Claude Code only. Another client of the Model Context Protocol reaches the tools, and reads the skills as plain pages.
*   The feed is only for a public wiki. A private wiki has no feed that a reader of feeds opens with a key.
*   Without scripts, a diagram or a story embedded in a page is a link to its document, a Mermaid block is its source, and a diagram of another kind written in the page is a line that names its kind: the drawing needs a script. The feed and the few words that the server draws around a page are not in the language that a person chose in the wiki: the feed is in English, and the words follow the language of the browser.
*   A person who is signed in and opens a public page sees for a moment what a visitor sees. The actions arrive with the screens, and on a phone the text goes down once to make room for them. A person who chose a theme that is not the one of the system sees the system's for that moment.
*   On paper a lonely-chart story is a line that says where it plays. Printed from the menu of the browser in the dark theme, a diagram keeps its dark ground and a draw.io diagram is a line; **Print** draws both for paper first.
*   The sitemap lists 50,000 documents at most, the limit of one file, and the wiki writes no second file.
*   The pages, the sitemap and the feed were read by a browser without scripts and parsed in the tests. No real search engine and no real reader of feeds was tried yet.
*   The installation for a server was tested on one machine with ARM, with certificates of its own. It was not tried yet on a server with a public name, nor on x86-64.
*   Comments are not in the export or in the mirror.
*   A wide Mermaid diagram that is not a graph, such as a sequence diagram with many participants or a gantt chart, is made smaller to fit a phone, and its letters with it.
*   A diagram written in the text of a page has no versions of its own, cannot be told by a story and cannot be shown by another page. A document has all three. Nothing moves a diagram from a page to a document: copy its block into a new document, and write the embed in its place.
*   A diagram written in a page is found only as a block that starts at the first column of a line. Inside a list or a quotation it stays code.
*   A diagram drawn in a page has 1 MiB at most, so a sketch with a large picture inside is a document. The screens refuse it. A page written through the API is not refused, and such a block cannot then be changed from the page.
*   A change checks the first 20 stories written in one page, and warns that the others are not checked.
*   A comment draws a Mermaid block and no other kind of diagram.
*   A diagram of a page that is edited where the page is read keeps no draft in the browser: closing the dialog discards what was not saved.
*   The diagrams in the text of a page are built in the Rust server. In the Node server a block of a kind other than Mermaid is code, and the guide that the tool `writing_guide` gives an agent for a page does not speak of them yet.
*   With the screens in Portuguese, what the server says stays in English: why a save or a sign-in was refused, the problems and the warnings of a change, what is wrong with a path, and the diagnostics of a story. So do three tools drawn inside a screen, which have no Portuguese of their own here: the palette of BPMN, the search of the text editor and the player of lonely-chart.
*   The messages by email say "the wiki", not the name that the owner gave it. On a public page the tab of the browser says the name from the start. On every other screen it says lonely-wiki until the page has loaded. Its icon stays the mark of lonely-wiki.
*   The menu of the owner is one list of at most 12 links, the same for everyone, without groups. The labels are in the one language the owner wrote them in.
*   A template is offered by **New document** only. A diagram inserted from the editor of a page starts blank, and an image or a file has no template.
*   On a phone held upright, a story can lose its labels. The player always draws a scene of 1920 by 1080 and leaves out letters smaller than 6 pixels, and a frame 348 pixels wide makes most of them smaller. A taller frame does not help. The outline of the player still names everything. The correction belongs to lonely-chart.
*   A text is written by several people at once. A drawing (Excalidraw, draw.io, BPMN) is still edited by one person at a time, in a document and in a page, and so is a document that does not exist yet. Two people who draw the same diagram of a page at once are asked which drawing stays. An agent enters no session: it proposes a change.
*   A session of writing together is in the memory of one server. A text that nobody saved is lost when the server restarts and every editor is closed, and the wiki runs as one process. The history says who saved a version, not who wrote each word.
*   Writing together was tried with several windows of one browser on one machine, not yet with people on different networks, a slow connection, or a proxy other than Caddy.
