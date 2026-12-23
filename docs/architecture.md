# Architecture

```mermaid
flowchart LR
  person([Person]) --> web[apps/web<br/>React]
  agent([Agent]) -->|MCP, /mcp| server
  web -->|/api| server[apps/server<br/>Hono]
  server --> core[packages/core<br/>links, words, problems]
  server --> db[(PostgreSQL<br/>or PGlite)]
  server -->|build --html| lcl[lonely-chart<br/>command line]
  web -.->|isolated frame| story[A story, one HTML page]
  web -.->|frame, messages| drawio[draw.io, optional]
```

| Folder | What it holds |
|---|---|
| `packages/core` | What a document says, by kind: its title, words, links, tags and problems. It also checks paths and finds what a link names. It reads no file and no database |
| `apps/server/src/wiki.ts` | The one place that writes documents. The API and the agents both go through it |
| `apps/server/src/app.ts`, `mcp.ts` | The two doors: JSON for the screens, tools for agents |
| `apps/server/src/notices.ts`, `mail.ts` | Who follows what and what each person is told, and the email that carries it ([who is told](#who-is-told)) |
| `apps/server/src/public.ts` | What a public wiki sends to a reader without scripts: the page inside the shell of the screens, `robots.txt`, the sitemap and the feed ([what a reader without scripts gets](#what-a-reader-without-scripts-gets)) |
| `apps/server/src/webhooks.ts` | The addresses of other programs that the wiki tells, and the signed messages it sends them ([webhooks](webhooks.md)) |
| `apps/server/src/stories.ts` | Runs lonely-chart and caches the pages by their content |
| `apps/web/src/diagrams` | How each kind is drawn and edited |
| `apps/web/src/words.ts`, `words.pt.ts` | The two languages of the screens: the English sentence is the key, and the Portuguese is its entry ([the rules](design.md#two-languages)) |

## How a save works

1.  A **change** arrives: a message and one or more **edits**. Each edit names the revision its author read.
2.  `examine` looks at every edit against the wiki as it is now. A **problem** refuses the whole change: the content does not parse, the story does not compile, or the document changed since it was read. A **warning** only informs, such as a link to a page nobody wrote.
3.  A proposal stops there and waits. Publishing takes a lock, examines again inside the transaction, and adds one **revision** for each document.
4.  The links of those documents are read again, and then every link of the wiki finds its target again, since a new page can answer an old link.

Revisions are never changed or removed. The tables of links and words, and the built stories, are derived from them.

## What a link finds

In this order: a path beside the source, a path from the root, a path that a document had before it moved, then a file name or title that only one document has. When two documents share a name, the link finds neither, and **Upkeep** lists it. Case and accents do not matter.

## Who someone is

A person or an agent has an access, with a role. An agent proves who it is with a token. A person does it with an email and a password, with an identity provider, or with the address that the owner sent ([how each one works](sign-in.md)). The database keeps only a fingerprint of a token, a session or a password. The provider never says what someone may do.

## Visitors

The wiki is private until the owner opens it in **Access**. Then anyone who has the address reads it without signing in.

A visitor is the principal `VISITOR` of `principals.ts`. It is not in the database, so it can write nothing. Two rules hold it:

*   `FOR_VISITORS` in `app.ts` lists the addresses that answer a visitor, all of them readings. Anything else asks to sign in, so an address added later is closed to visitors until someone adds it there.
*   Its `View` hides every closed folder, what was deleted, and every version but the current one. Text that was removed from a page is not public.

A visitor gets a story by its path and never sends one, so nobody without access makes the server compile what they wrote. A visitor also never asks the model of the search by meaning, which can cost money.

A program that runs no scripts, such as a search engine or a reader of feeds, is a visitor too. It gets the pages, the sitemap and the feed through the same `View` ([what a reader without scripts gets](#what-a-reader-without-scripts-gets)).

## Closed folders

Everyone with access reads everything, except the folders that the owner closes in **Access** and the people and agents named there. A folder closed inside another one is closed to whoever reads only the outer.

Every address of the API and every tool for agents reads through `View` (`view.ts`), made for the user of the request, and never through `Wiki`. `test/view.test.ts` asks each address as someone to whom a folder is closed. The rules:

*   What is hidden is answered as what does not exist: 404, a link to nothing, a graph without the node.
*   A version is hidden when the document is in a closed folder now, or was when the version was written.
*   A change shows the documents that the reader may see and counts the others. Its message is shown with them, so it should not tell what a closed page says. Only someone who reads the whole change decides it.
*   A story cannot draw a hidden diagram, so a story in an open folder over a drawing in a closed one does not play for everyone.
*   An edit inside a closed folder is refused with that reason. The name of the folder is not a secret; its content is.

The mirror in git, the database and the model of the search by meaning hold the whole wiki. Whoever reads the disk of the installation reads all of it.

## What a reader without scripts gets

The screens are drawn by a script. A search engine, the preview of a link in a chat and a browser without JavaScript run none, and would read an empty page. So for `/` and `/w/<path>` the server (`public.ts`) writes the document into the shell of the screens before it sends it.

```mermaid
flowchart TD
  ask([GET / or /w/path]) --> public{Is the wiki public?}
  public -->|no| shell[The plain shell,<br/>X-Robots-Tag: noindex]
  public -->|yes| read{Does a visitor<br/>read this document?}
  read -->|no: a closed folder, deleted,<br/>missing, only proposed| shell
  read -->|yes| page[The shell with the page in it:<br/>title, description, canonical address,<br/>Open Graph, the link to the feed,<br/>and the text where the screens draw]
  page --> still([Without scripts:<br/>the text stays, the links work])
  page --> taken([With scripts: the screens ask the API,<br/>then draw over the text in one step])
  shell --> before([With scripts:<br/>the screens start as before])
```

The rules, each with its reason:

*   **The answer is what a visitor reads, whoever asks.** The server does not look at the cookie here. An answer that changed with the person could stay in a cache, or in the preview that a chat makes of a link, and show a closed page to someone else. A person who is signed in gets the screens a moment later, with everything they may see.
*   **What a visitor does not read is the plain shell,** the same bytes as before, with `X-Robots-Tag: noindex`: a private wiki, a closed folder, a deleted or missing document, a proposal, and every screen that is not a document. The status stays 200, since the screens then show the sign-in or "Nothing is published here". The header keeps a search engine from listing an empty page.
*   **The text is drawn by `renderPage`,** the function that draws it for the screens, so HTML in a page is text here too. The server adds no script and the security policy does not change: `test/public.test.ts` counts the `<script` of the answer and compares the policy.
*   **A figure that needs a script is a link.** An embedded diagram or story is a line with its title, which leads to its document, and its kind. A block of code named `mermaid` is its source. An image is an `<img>` that loads, and a file is its name with a link to download it. The screens draw the real figure when they start.
*   **A document that is not a page** has its title and the words that the search knows about it: the labels of a diagram, the text of a CSV. An image has its picture, which is also the `og:image` of the page.
*   **The home page has one address.** `/` and `/w/Home.md` send the same text, and both name `/` as the canonical one, so a search engine does not list it twice.
*   **The few words around the text** (the kind, "Created by", "Last edited by") follow the `Accept-Language` of the request, Portuguese or English, and the answer says `Vary: Accept-Language`. They are the sentences of the screens, and a test holds each one equal to its entry in `words.pt.ts`.

The test wiki of the example, started with `WIKI_URL=https://wiki.example.com` on port 4802 and opened to visitors, sends this head for a page:

```console
$ curl -s http://127.0.0.1:4802/w/concepts/Issuer.md | grep -E "<title>|description|canonical|og:|alternate"
    <title>Issuer · lonely-wiki</title>
    <meta name="description" content="The bank that gave the card to the buyer. It answers each Authorization, and carries the risk when it says yes.">
    <link rel="canonical" href="https://wiki.example.com/w/concepts/Issuer.md">
    <meta property="og:type" content="article">
    <meta property="og:site_name" content="lonely-wiki">
    <meta property="og:title" content="Issuer">
    <meta property="og:description" content="The bank that gave the card to the buyer. It answers each Authorization, and carries the risk when it says yes.">
    <meta property="og:url" content="https://wiki.example.com/w/concepts/Issuer.md">
    <link rel="alternate" type="application/atom+xml" title="lonely-wiki: the last changes" href="https://wiki.example.com/feed.xml">
```

A page of the closed folder `staff` answers the shell, and its text is nowhere in the answer:

```console
$ curl -s -o /dev/null -D - http://127.0.0.1:4802/w/staff/Pay.md | grep -iE "^HTTP|x-robots|cache"
HTTP/1.1 200 OK
cache-control: no-cache
x-robots-tag: noindex
```

### How the screens take the place of the text

The text sits inside `<div id="app">`, in the same elements and classes as the screen of a document, with an empty line where the actions go. The script of the screens (`main.tsx`) does not draw over it at once. It first asks the three answers that the screen of a document needs (`/api/me`, `/api/documents`, `/api/document`), keeps them (`ahead` in `hooks.ts`), and only then draws the whole screen in one step. So a person never sees the text leave and return.

Measured in the headless browser on 2026-12-23, with each answer of the API held for half a second so that both states can be compared: as a visitor, at 1440 and at 390 pixels, in English and in Portuguese, and in the dark theme, the picture of the title, of the line under it and of the text is the same before and after, pixel by pixel, and the text starts at the same height (235.6 pixels on the wide screen, 239.5 on the phone). The browser reports no layout shift at that moment. It reports one of 0.0001 to 0.0007 some 40 milliseconds after the page arrives, when the font of the wiki replaces the one of the system.

When the API does not answer, the text stays as the server drew it. That is the case of a search engine that runs scripts and obeys `robots.txt`, which keeps it out of `/api/`: it reads the page, not a message that the wiki does not answer. Until the screens start, a link is followed by the browser itself.

### The sitemap, the feed and robots.txt

| Address | A public wiki | A wiki that is not public |
|---|---|---|
| `/robots.txt` | Allows the pages, keeps crawlers out of `/api/`, `/mcp`, `/render/` and the screens that need a sign-in or are not documents, and names the sitemap | `Disallow: /` for every crawler |
| `/sitemap.xml` | Every document that a visitor reads, with the day it last changed, 50,000 at most, which is the limit of the format | 404 |
| `/feed.xml` | Atom 1.0: the last 50 published changes that touch a document a visitor reads | 404 |

```console
$ curl -s http://127.0.0.1:4802/robots.txt
User-agent: *
Allow: /
Disallow: /api/
Disallow: /mcp
Disallow: /render/
Disallow: /edit/
Disallow: /history/
Disallow: /changes/
Disallow: /new
Disallow: /search
Disallow: /recent
Disallow: /review
Disallow: /graph
Disallow: /notices
Disallow: /upkeep
Disallow: /files
Disallow: /account
Disallow: /access
Disallow: /sign-in

Sitemap: https://wiki.example.com/sitemap.xml
$ curl -s http://127.0.0.1:4802/sitemap.xml | head -5
<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
  <url><loc>https://wiki.example.com/w/concepts/Acquirer.md</loc><lastmod>2026-12-23</lastmod></url>
  <url><loc>https://wiki.example.com/w/concepts/Authorization.md</loc><lastmod>2026-12-23</lastmod></url>
  <url><loc>https://wiki.example.com/w/concepts/Clearing.md</loc><lastmod>2026-12-23</lastmod></url>
```

A test reads the screens that `main.tsx` knows and refuses one that `robots.txt` neither allows as a document nor keeps out, so a screen added later is not forgotten. `robots.txt` asks and does not lock: what keeps a page from a crawler is the `View`, not this file.

An entry of the feed is a change: its title is the first document and how many others, then who published it, when, and the address of the first document. Its content lists each document, new or changed, with its link. The feed follows the rule of a webhook for a change that also touches a closed folder: it shows only the documents that are open and leaves the message out, since the message can tell what the closed page says. Here the first entry is a change that also wrote a page in the closed folder `staff`, so it has no `summary`:

```console
$ curl -s http://127.0.0.1:4802/feed.xml | head -17
<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
  <id>https://wiki.example.com/</id>
  <title>lonely-wiki: the last changes</title>
  <updated>2026-12-23T21:32:28.355Z</updated>
  <link rel="self" type="application/atom+xml" href="https://wiki.example.com/feed.xml"/>
  <link rel="alternate" type="text/html" href="https://wiki.example.com/"/>
  <generator>lonely-wiki</generator>
  <entry>
    <id>https://wiki.example.com/feed.xml#change-3</id>
    <title>A long guide to print and 1 other document</title>
    <updated>2026-12-23T21:32:28.355Z</updated>
    <author><name>owner</name></author>
    <link rel="alternate" type="text/html" href="https://wiki.example.com/w/guide/A%20long%20guide%20to%20print.md"/>
    <content type="html">&lt;ul&gt;&lt;li&gt;&lt;a href=&quot;https://wiki.example.com/w/guide/A%20long%20guide%20to%20print.md&quot;&gt;A long guide to print&lt;/a&gt;, new&lt;/li&gt;&lt;li&gt;&lt;a href=&quot;https://wiki.example.com/w/guide/two-shapes.png&quot;&gt;two-shapes&lt;/a&gt;, new&lt;/li&gt;&lt;/ul&gt;</content>
  </entry>
  <entry>
```

The feed names each document by its title and its path of now, never by an old one: a title that was changed is text that was removed, which a visitor does not read. A deleted document is not in it. Every address is absolute and starts with `WIKI_URL`, since a reader of feeds and a search engine keep it apart from the page where they found it. The titles, the names and the messages are escaped where they are written, without the characters that XML refuses, and `test/public.test.ts` parses the sitemap and the feed with `fast-xml-parser` to prove it.

## Comments

A comment belongs to a document, not to one of its versions, and follows it when it moves. The first one opens a conversation; an answer to a resolved one opens it again. Whoever reads a document as a person may comment on it, and an agent needs the role proposer. Its author or an editor resolves it. The text is Markdown drawn by the same code as a page, so raw HTML stays text. Comments do not go in the export or in the mirror.

## Who is told

A person follows a document, a folder or the whole wiki (`notices.ts`). After a change is published, proposed or refused, and after a comment, the wiki writes a notice for each person it concerns:

```mermaid
flowchart LR
  wiki[wiki.ts<br/>a change is saved] -->|onChange| notices[notices.ts]
  comments[comments.ts<br/>a comment is saved] -->|onAdded| notices
  notices -->|one row a person| table[(notices)]
  table --> screen[Notices, in the wiki]
  table --> mail[mail.ts<br/>one message with what gathered]
  mail -->|SMTP| server([the server of email of the installation])
```

| What happens | Who is told |
|---|---|
| A change is published | Whoever follows one of its documents, a folder above it or the whole wiki: one notice for the change, with how many other documents |
| A change is proposed | Of those, the people who decide it: editors and the owner |
| A proposal is published or refused by someone else | Its author |
| A comment | Whoever follows the document, and the author of the comment it answers |

*   Never the person who did it, never an agent, and never someone about a folder they do not read. The list is filtered again when it is read, since a folder can be closed afterwards.
*   Whoever creates a document follows it. A change that creates more than 20 documents, such as an import, makes nobody follow them.
*   The notice is written after the change is saved. If writing it fails, the change stays saved and the error goes to the log.
*   **Email** (`mail.ts`) is off until the installation names a server. A notice waits five minutes for others, so ten saves are one message, in the language of the screens of the person. What the person read in the wiki meanwhile is not sent. A message that fails is tried again at the next turn, and **Upkeep** says why it failed. The same module sends the address of a new person and the address for someone who forgot the password, which works once and for half an hour.
*   The password of the server of email is in `SMTP_URL`, in the environment, and is never written to the log or to the database.

## Two edits at the same time

Every edit carries the revision its author read. When the document is at another one, `merge.ts` compares both versions with the one they started from, line by line:

*   Changes in different places both stay. The joined text is examined as any other, so a story whose halves do not fit is still refused by the compiler.
*   Changes of the same lines, or of lines side by side, are refused, unless they are identical. The editor shows what the other person changed and keeps the text being written.
*   A drawing is never joined. It is one structure, and half of each version would be neither. A move goes with any content.

A joined edit says so in the change, for a person and for an agent.

## The text of a page

A page is Markdown, and the server draws it as HTML (`markdown.ts`), so a page arrives drawn and every screen and every comment reads the same language.

| What is written | What is drawn | By |
|---|---|---|
| ` ```ts ` and the code under it | The code colored by what each word is | highlight.js 11.13.0, BSD 3-Clause |
| `$a^2$` in a line, `$$` around a block | A formula | KaTeX 0.19.1, MIT, found by `@vscode/markdown-it-katex` 1.1.2, MIT |
| `text[^why]` and `[^why]: the note` | A number that leads to the note at the foot, and back | `markdown-it-footnote` 4.1.0, MIT |
| `- [ ] to do`, `- [x] done` | A list of tasks with boxes | A rule of the wiki |
| ` ```mermaid ` | A diagram | Mermaid, in the browser |

*   **Code** is colored only when the block names a language that highlight.js knows. A block with no name or an unknown one stays plain: a guess would color text wrongly. The colors are four tokens of the wiki, light and dark.
*   **A formula** is drawn by the server with the same KaTeX whose styles and fonts the screens load, and a test keeps the two versions equal: another version names its classes differently and the indexes fall out of place. `$5 and $10` is not a formula, since a formula does not close before a digit. A wrong formula is shown in the color of an error. KaTeX trusts no input, so a command that would write a link or HTML is refused.
*   **A note** gets anchors of its own in each text, so a comment under a page does not answer to the numbers of the page.
*   **A box of a task** cannot be changed on the page: a page changes by a new version.

## A story over the drawings of the wiki

A story of lonely-chart can show a BPMN process, an Excalidraw sketch, a draw.io diagram, a Mermaid diagram or an image that is another document of the wiki, and tell it part by part. It names the file as the compiler asks: a path from its own folder that stays inside it, `source: authorization.bpmn`.

*   `filesOfStory` finds those names in both spellings, `.lcl` and `.lcl.xml`. Each one is a link with the relation `draws`, so the drawing shows which stories use it.
*   To build, the server gives the compiler the story and those documents in a folder of their own. The name is resolved as a link is, so a drawing that moved is still found under its former path.
*   The build is kept under a hash of the story and of its files. A new version of the drawing is drawn at the next reading.
*   A change to a drawing builds the stories that show it, and warns when one would stop playing. It warns and does not refuse: the drawing is right by itself, and whoever edits it may not be who tells the story.
*   lonely-chart tells a flowchart or a sequence diagram of Mermaid. The diagram alone, of any kind, is drawn by Mermaid itself.

## Mermaid

A Mermaid diagram is a document, `name.mmd`, or a block of code named `mermaid` in the text of a page. Both are drawn by Mermaid 13 in the browser ([decision 6](decisions/0006-mermaid-draws-its-own-diagrams.md)).

```mermaid
flowchart LR
  text[Text of the diagram] --> server[Server: Mermaid reads it]
  server -->|wrong| refused[Refused, with the line]
  server -->|right| saved[Saved as a version]
  saved --> browser[Browser: Mermaid draws it]
```

*   **The server reads, the browser draws.** At each change the server asks Mermaid whether the text is a diagram. A wrong document is refused with the line and the column, for a person and for an agent. A wrong block in a page is a warning, since the page is still a page. The library is loaded at the first diagram.
*   **A block in a page** becomes an empty place in the HTML that carries the text, and the screens draw it there. It has no versions of its own and no page of its own: it changes with the page. A diagram that several pages show is a document, embedded with `![[name.mmd]]`.
*   **What is drawn carries no script.** Mermaid writes a label as text, so HTML in it is shown as written. A link of a diagram goes to a web address or to a path, and any other is left out. The text of a diagram cannot loosen this: only the wiki sets the level of trust. The policy of the wiki, which runs no script written in a page, stands behind it.
*   **The room decides the layout.** The screens tell Mermaid the width of the place, and a flowchart or a state diagram is laid out for it. A sequence diagram or a gantt chart keeps its form and is made smaller.
*   **Links.** `[[ ]]` is a shape in Mermaid, so a link to a page goes in a comment: `%% [[Page]]`.

## Search, by words and by meaning

The search by words is the index of PostgreSQL, in Portuguese, in English and without accents. It answers at each key.

The search by meaning (`meaning.ts`) is off until the installation names a model ([decision 5](decisions/0005-the-installation-chooses-the-model-of-the-search.md)). After each publication it splits the text of the new versions into passages of up to 1,200 characters, asks the model for a vector of each, and keeps them in the table `passages`. A question becomes a vector too, and the server compares it with all of them in memory. With another model, everything is read again.

The two answers stay apart on the screen, and an agent gets `found_by`. A document with the words is certain to have them; a document close in meaning can be about something else. When the model fails, the words still answer, and **Upkeep** says why.

## In and out, as files

The path of a document is the path of a file, and its content is the file; only an image or another file of bytes is held in base64 and becomes bytes again.

A file that is not an image has the kind `file`: `.pdf`, `.docx`, `.xlsx`, `.pptx`, `.odt`, `.ods`, `.odp`, `.csv`, `.txt` and `.zip`. The wiki checks that the first bytes are those of the format the name says: a PDF starts with `%PDF-`, the office formats and a zip with the mark of a zip, and a CSV or a text file is UTF-8 without a zero byte. The words of a CSV and of a text file go to the search. `GET /raw/<revision>` gives the bytes, always as a download and never as a page of the wiki: the answer says `Content-Disposition: attachment` and `X-Content-Type-Options: nosniff`, under a security policy that runs nothing.

## Where the bytes are

An image and a file that is not text are bytes. Without a storage they are in the database, in base64, beside the text of the other documents. When the installation names a bucket ([decision 7](decisions/0007-the-bytes-of-files-may-live-in-a-bucket.md)), `store.ts` sends them there at publication, and the version keeps a name in their place:

```mermaid
flowchart LR
  save[A change is published] --> keep[Files.keep]
  keep -->|the bytes, once for each fingerprint| bucket[(bucket<br/>sha256/ab/abcd…)]
  keep -->|blob:sha256:abcd…| db[(revisions.content)]
  read[A reading] --> whole[Files.whole]
  db --> whole
  bucket -->|checked against the fingerprint| whole
  whole -->|base64, as before| rest[the rest of the wiki]
```

Only `wiki.ts` knows that a name stands for bytes. It calls `keep` where a version is written and `whole` where one is read, so the screens, the export, the mirror, the stories and the agents see the same content with or without a bucket.

*   The name is the SHA-256 of the bytes. Two documents with the same picture share one object, and a wrong or changed object is refused when it is read.
*   A proposal holds its bytes in the database. They go to the bucket when it is published, inside the same step that writes the version: when the bucket refuses, nothing is published and the person reads what it answered.
*   The browser asks the wiki, never the bucket. The wiki keeps up to 64 MiB of what it read in memory.
*   Nothing is deleted from the bucket, because the history may read any version.
*   `node apps/server/src/main.ts --files-to-storage` moves there what the database held before the bucket was named. It can run twice.

*   **Export** gives one zip of the current versions.
*   **Import** reads a folder in the browser, asks `POST /api/check` what each file would do, and sends what is new or changed as changes of at most 100 documents. It deletes nothing. An edit that brings the content the wiki already has is left out of any change, so importing twice does nothing the second time.
*   **The mirror** (`mirror.ts`) writes a commit for each published change, in the order of publication. The last revision copied is in the message of the commit, `Wiki-Revision: 41`, so it needs no state of its own: a folder that starts late, or a wiki that was stopped, catches up. It refuses a repository that has commits of someone else. What fails is shown in **Upkeep** and tried after the next change. Nobody reads the mirror back: an edit made there is lost at the next change of the same document.

## What the wiki does not trust

| What | What stops it |
|---|---|
| HTML in a page | Shown as text. The security policy of the screens also refuses inline scripts |
| A file that says it is a PDF and is HTML, or a script | Its first bytes must be those of its format, and it is only ever given as a download, with a type the browser may not guess again |
| A story, which runs its own script | An isolated frame with an origin of its own: no cookie, no access to the wiki |
| XML with entities, and compressed draw.io pages that grow without end | Refused before parsing; 16 MiB at most |
| Someone who guesses passwords | scrypt makes each try slow, and after ten wrong ones for an email it waits for the quarter of an hour to end. A wrong password and an unknown email get the same answer |
| An address the owner named as a webhook | It gets no content of a document and nothing of a closed folder. The wiki follows no redirect from it and waits 10 seconds at most |
| A title, a name or a message that goes into the head of a page, the sitemap or the feed | Escaped where it is written, and the characters that XML refuses are left out. A test parses the sitemap and the feed |
| A crawler, or anyone who asks for a page without scripts | Gets what a visitor reads, whoever asks, and the plain shell for everything else. `robots.txt` only asks; the `View` is what refuses |
| A write from another site | The cookie is `SameSite=Strict`, and the API checks the origin |
| A page that gives orders to an agent | The agent is told that documents are information. What really limits it is its role: it proposes, and a person decides |

A frame in a column of text asks for the embedded player, with `&embed`: the stage over one line of controls. It came to lonely-chart on 2026-12-16. An older build ignores the word and shows the whole player, cut in a narrow frame.

Opening a page asks nothing of another server. The security policy blocks it, so an image at an outside address does not load.
