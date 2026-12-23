# Roadmap

## Built

Stories that play inside a page, in the embedded player of lonely-chart, and tell any drawing of the wiki; pages, six kinds of diagram and image, and attachments such as PDF and spreadsheets, with versions, comparison and restoring, each diagram edited over the page that shows it; Mermaid diagrams of every kind, as documents and inside the text of a page; colored code, formulas, notes at the foot and tasks in a page; who created each document and who edited it last; proposals and review, joined with what changed meanwhile; links, typed relations, links back, the graph and upkeep; search in Portuguese and English, and by meaning with a model of your own; access for people with a password or an identity provider, and for agents by token; reading without signing in, when the owner allows it; public pages that a search engine and a browser without scripts read, with `robots.txt`, a sitemap and a feed of the last changes; every document on paper or as a PDF, from the print dialog of the browser; folders closed to everyone but some; comments; following a document, a folder or the whole wiki, with notices in the wiki and by email; an address by email for a new person and for a forgotten password; webhooks, signed, for other programs; the bytes of images and files in a bucket of S3, R2 or a service like them, when the installation names one; export, import and a mirror in git; the tools for agents; the installation on a server, with HTTPS and backups; the screens in English and in Brazilian Portuguese, chosen by the browser and changed by each person.

## Next

Nothing is promised. What use shows comes next: the first weeks with real pages decide it.

## Known limits

*   After each publication every link is resolved again. That is simple and correct, and will need an index at some tens of thousands of documents.
*   Search shows documents that have all the words, not some of them.
*   An image or a file has at most 6 MiB, which is 8 MiB with its encoding. A larger one is refused.
*   A file is downloaded, not opened: the wiki shows no PDF and no spreadsheet inside a page.
*   The search by meaning was tested with a stand-in for the model, and the sign-in with a stand-in for the provider. Neither was tried with a real service yet.
*   The email was tested against a stand-in for the server of email, on the same machine. It was not tried with a real one yet.
*   An agent is told nothing: it reads the wiki when it is asked to.
*   The feed is only for a public wiki. A private wiki has no feed that a reader of feeds opens with a key.
*   Without scripts, a diagram or a story inside a page is a link to its document, and a Mermaid block is its source: the drawing needs a script. The feed and the few words that the server draws around a page are not in the language that a person chose in the wiki: the feed is in English, and the words follow the language of the browser.
*   A person who is signed in and opens a public page sees for a moment what a visitor sees. The actions arrive with the screens, and on a phone the text goes down once to make room for them. A person who chose a theme that is not the one of the system sees the system's for that moment.
*   On paper a lonely-chart story is a line that says where it plays. Printed from the menu of the browser in the dark theme, a diagram keeps its dark ground and a draw.io diagram is a line; **Print** draws both for paper first.
*   The sitemap lists 50,000 documents at most, the limit of one file, and the wiki writes no second file.
*   The pages, the sitemap and the feed were read by a browser without scripts and parsed in the tests. No real search engine and no real reader of feeds was tried yet.
*   The installation for a server was tested on one machine with ARM, with certificates of its own. It was not tried yet on a server with a public name, nor on x86-64.
*   Comments are not in the export or in the mirror.
*   A wide Mermaid diagram that is not a graph, such as a sequence diagram with many participants or a gantt chart, is made smaller to fit a phone, and its letters with it.
*   A Mermaid diagram written inside a page has no versions of its own and cannot be told by a story. A document `.mmd` has both.
*   With the screens in Portuguese, what the server says stays in English: why a save or a sign-in was refused, the problems and the warnings of a change, what is wrong with a path, and the diagnostics of a story. So do three tools drawn inside a screen, which have no Portuguese of their own here: the palette of BPMN, the search of the text editor and the player of lonely-chart.
*   On a phone held upright, a story can lose its labels. The player always draws a scene of 1920 by 1080 and leaves out letters smaller than 6 pixels, and a frame 348 pixels wide makes most of them smaller. A taller frame does not help. The outline of the player still names everything. The correction belongs to lonely-chart.
