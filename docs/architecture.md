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
| `crates/core`, `crates/server` | The server in Rust, which is being written to take the place of `apps/server`. Its foundation and the documents are built ([the server in Rust](#the-server-is-being-written-again-in-rust)) |
| `apps/server/src/wiki.ts` | The one place that writes documents. The API and the agents both go through it |
| `apps/server/src/app.ts`, `mcp.ts` | The two doors: JSON for the screens, tools for agents |
| `agent-kit` | The plugin that an agent installs: the address of the tools, and four skills that say how to use them. It holds no code and no token, and a test compares it with the tools the server offers ([the kit](agents.md#the-kit)) |
| `apps/server/src/principals.ts`, `passwords.ts` | Who has access and how each one proves it: tokens, passwords, sessions and the brake on guessing ([who someone is](#who-someone-is)) |
| `apps/server/src/second-factor.ts` | The codes of an authenticator app, the address that gives it the key, and the recovery codes ([the second factor](#the-second-factor)) |
| `packages/core/src/passages.ts`, `apps/server/src/highlights.ts`, `mentions.ts` | A passage of a page and where it is found, the highlights of each person and what many people highlighted, and the people that a comment names ([a passage of a page](#a-passage-of-a-page)) |
| `apps/server/src/together.ts` | The sessions in which several people write one text, and the save of that text ([several people in one text](#several-people-in-one-text)) |
| `apps/server/src/reads.ts` | How many times each document was opened on each day ([what is counted](#what-is-counted)) |
| `apps/server/src/notices.ts`, `mail.ts` | Who follows what and what each person is told, and the email that carries it ([who is told](#who-is-told)) |
| `apps/server/src/public.ts` | What a public wiki sends to a reader without scripts: the page inside the shell of the screens, `robots.txt`, the sitemap and the feed ([what a reader without scripts gets](#what-a-reader-without-scripts-gets)) |
| `apps/server/src/webhooks.ts` | The addresses of other programs that the wiki tells, and the signed messages it sends them ([webhooks](webhooks.md)) |
| `apps/server/src/settings.ts`, `favorites.ts` | The name, the logo and the menu that the owner gives the wiki, and the documents that each person marked ([the wiki of its people](#the-wiki-of-its-people)) |
| `apps/server/src/stories.ts` | Runs lonely-chart and caches the pages by their content |
| `apps/web/src/diagrams` | How each kind is drawn and edited |
| `apps/web/src/visual` | The visual editor of a page: what it finds in the text, what it draws over it, and the commands of the toolbar ([the visual editor](#the-visual-editor-of-a-page)) |
| `packages/core/src/suggest.ts`, `apps/server/src/related.ts`, `sources.ts`, `apps/web/src/suggestions.tsx`, `cite.ts` | What the wiki suggests beside the text of a page: the rules that read the text, the documents close to a paragraph, the papers asked of Crossref, the panel, and the form of a citation ([what the wiki suggests](#what-the-wiki-suggests-while-a-page-is-written)) |
| `apps/web/src/words.ts`, `words.pt.ts` | The two languages of the screens: the English sentence is the key, and the Portuguese is its entry ([the rules](design.md#two-languages)) |

## The server is being written again in Rust

The server that this page describes is the Node one, in `apps/server`, and it is the one that runs the wiki. A server in Rust is being written to take its place, for speed and for less memory ([decision 12](decisions/0012-the-server-is-written-in-rust.md)). It is in two crates: `crates/core`, the rules of `packages/core` in Rust, and `crates/server`, everything that touches the database, the network and the disk.

Today the Rust server has its foundation: the rules that read a document, the database with the same migrations, the people and their rights with the second factor, groups and the rules of folders, and what stands in front of every address. It has the modules that speak to other servers, the notices and the email. It has the documents: `wiki`, the one place that writes them, and `view`, the wiki as one person may see it, with the addresses of the changes, the history, the versions, the search, the graph, the stories and the export. It draws a page as HTML and checks a Mermaid diagram before it is saved, with the answers of the Node server ([the text of a page](#the-text-of-a-page)). It has the comments, the highlights, the favorites, the count of readings, the settings, the public pages, the mirror in git, and the sessions in which several people write one text, with `yrs` in the place of `yjs`. The tools for agents and the addresses that the screens ask first are in the Node server only. [The server in Rust](server-in-rust.md) says what is built, how the rest is ported, and in which order.

While both servers exist, three things keep them the same:

*   The cases of `fixtures/core/` are read by the tests of `packages/core` and of `crates/core`, and the cases of `fixtures/server/` by the tests of both servers. The guides of the Rust server are written from `guides.ts` by `node tools/guides.mjs`. The pages of `fixtures/markdown/` and what highlight.js, KaTeX and Mermaid answer in `fixtures/engine/` are written by the Node server and asked of the Rust one in the same way.
*   A migration is added to `apps/server/src/db.ts` and to `crates/server/src/migrations.rs`, the same statement in both, and a test fails when the two lists differ. A database that one server made opens with the other.
*   `pnpm compare` sends the same requests to both servers and prints where the answers differ.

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

## The second factor

Someone who signs in with a password can add the code of an authenticator app ([decision 8](decisions/0008-the-second-factor-is-the-code-of-an-app.md)). The functions are in `second-factor.ts`, with no library: `node:crypto` makes the codes. What the database keeps is written by `principals.ts`.

```mermaid
sequenceDiagram
  participant B as Browser
  participant W as Wiki
  B->>W: POST /api/session, email and password
  W-->>B: 202, and a ticket in a cookie that goes only to /api/session
  Note over B,W: No session exists. No other address answers to the ticket.
  B->>W: POST /api/session/code, the code of the app or a recovery code
  W-->>B: 200, the session in its cookie, and the ticket is spent
```

*   **The codes** are TOTP as in RFC 6238, with SHA-1, six digits and a step of 30 seconds: what every authenticator app reads. The tests check the vectors of RFC 6238 appendix B, of RFC 4226 appendix D and the base32 of RFC 4648.
*   **A clock that drifts.** The wiki accepts the code of its own step, of the one before and of the one after.
*   **A code passes once.** The step of the last code that passed is kept, and the statement that writes it only writes a later step. Two requests with the same code at the same moment make one session.
*   **Wrong codes are slowed as wrong passwords are:** ten for one person, then the next tries wait for the quarter of an hour to end, with the same `Brake`. The count is by person and not by ticket, so a new ticket does not start it again, and it is the same count wherever a code is typed. With three codes accepted at a time, ten tries find one of them with a chance of about 1 in 33,000.
*   **The ticket** is what the browser holds between the password and the code. It lasts five minutes and is spent by the right code. The database keeps its fingerprint in a table of its own, `tickets`, that only the step of the code reads, so it is not a session: `byToken` does not know it. Its cookie cannot be read by a script and goes only to `/api/session` and the address under it.
*   **The address for a forgotten password** gives a ticket too when the person has a second factor. Until the code is right the password and the sessions stay as they were, so someone who only reads the email of the person changes nothing.
*   **What turns it off without a code:** **Reset the password** by the owner in **Access** (`renew`), and `--sign-in` and `--new-owner-address` for the owner (`ownerToken`). The owner vouches for the person, and whoever runs the server is the owner. Signing in with an identity provider asks no code, since the provider has its own, and an agent proves who it is with a token.
*   **Recovery codes** are ten, of 60 random bits each. The database keeps their SHA-256, and deletes one when it is used.
*   **The key of the app is kept as it is,** in `second_factors.secret`. The server needs it to compute the code that it compares, so it cannot be a fingerprint. Whoever reads the database of the wiki, or a copy of it, reads the key and can make the codes. A key that no code confirmed yet is in the same table, is not a factor, and waits an hour for its code.
*   **The QR code** is made by the server from the address `otpauth://totp/…` and answered as rows of dark and light modules (`uqr` 0.1.3, MIT, which brings no other package). The screens draw it as an SVG of the page (`qr.ts`), so the key goes to no other server.

| Address | Who | What it does |
|---|---|---|
| `POST /api/session` | Anyone | The first step. Answers 202 and `{ "second_factor": true }` when a code is still needed |
| `POST /api/session/code` | Whoever holds a ticket | `{ code }`: the code of the app, or a recovery code. Answers the person and the session |
| `POST /api/account/second-factor/start` | A person with a password | `{ current }`: the password. Answers the key, its address and its QR code, once |
| `POST /api/account/second-factor/confirm` | The same | `{ code }`. Turns the factor on and answers the ten recovery codes, once |
| `POST /api/account/second-factor/recovery-codes` | A person with the factor | `{ code }`. Answers ten new recovery codes, and the old ones stop |
| `POST /api/account/second-factor/off` | The same | `{ current, code }`. Turns the factor off |

`GET /api/me` says `second_factor` and how many `recovery_codes` are left, and `GET /api/access` says `second_factor` for each access.

## Visitors

The wiki is private until the owner opens it in **Access**. Then anyone who has the address reads it without signing in.

A visitor is the principal `VISITOR` of `principals.ts`. It is not in the database, so it can write nothing. Two rules hold it:

*   `FOR_VISITORS` in `app.ts` lists the addresses that answer a visitor, all of them readings. Anything else asks to sign in, so an address added later is closed to visitors until someone adds it there.
*   Its `View` hides every closed folder, what was deleted, and every version but the current one. Text that was removed from a page is not public.

A visitor writes one thing: that a document was opened (`POST /api/read`), which adds one to a count and says nothing about who opened it.

Two addresses answer without a session even in a wiki that is not public, because the sign-in page needs them: `GET /api/sign-in`, with the ways to sign in, the name and the address of the logo, and `GET /logo`, with that one image ([the wiki of its people](#the-wiki-of-its-people)).

A visitor gets a story by its path and never sends one, so nobody without access makes the server compile what they wrote. A visitor also never asks the model of the search by meaning, which can cost money.

A program that runs no scripts, such as a search engine or a reader of feeds, is a visitor too. It gets the pages, the sitemap and the feed through the same `View` ([what a reader without scripts gets](#what-a-reader-without-scripts-gets)).

## Closed folders

Everyone with access reads everything, except the folders and the pages that the owner closes in **Access** and the people, agents and groups named there. A folder closed inside another one is closed to whoever reads only the outer.

```mermaid
flowchart LR
  person["A person or an agent"] -- "is in" --> group["A group"]
  rule["A rule<br/>read, or write"] -- "names" --> person
  rule -- "names" --> group
  rule -- "is about" --> folder["A folder<br/>people/"]
  rule -- "or about" --> page["One document<br/>by its number"]
```

A rule (`closed_folders`, with `folder_readers` and `folder_groups`) is about a folder, kept as text, or about one document, kept by its number, so the rule goes with the document when it moves. A path has one rule. A rule has a mode:

*   **`read`** closes: only the named read there. `principals.hidden` gives a request the folders and the pages that its user does not read, and `View` takes them out of every answer.
*   **`write`** protects: everyone reads, and only the named change. `Principal.protected`, read with the session, lists what the user does not change. `mayPublish` answers no for a path under one of them, whatever the role, so the change is a proposal, and `Wiki.apply` refuses whoever publishes or approves a change with such a path, where the document is now too. A rule limits and never gives: someone it names still needs the role.

Someone is named by a rule when it names them or a group (`groups`, `group_members`) that they are in. The owner is in no list and passes every rule. A group that is removed leaves its rules without it, so nothing opens.

A rule for a document compares the whole path, and one for a folder compares the start (`covers`). The questions that filter in the database (the search, the upkeep) compare the start for both, so with a page `a.md` closed, a document named `a.md.md` is left out of those lists for the same readers. That hides more, never less.

Every address of the API and every tool for agents reads through `View` (`view.ts`), made for the user of the request, and never through `Wiki`. `test/view.test.ts` asks each address as someone to whom a folder is closed. The rules:

*   What is hidden is answered as what does not exist: 404, a link to nothing, a graph without the node.
*   A version is hidden when the document is in a closed folder now, or was when the version was written.
*   A change shows the documents that the reader may see and counts the others. Its message is shown with them, so it should not tell what a closed page says. Only someone who reads the whole change decides it.
*   A story cannot draw a hidden diagram, so a story in an open folder over a drawing in a closed one does not play for everyone.
*   An edit inside a closed folder is refused with that reason. The name of the folder is not a secret; its content is.
*   Whoever follows a closed folder or page is told of a change there only while a rule names them, by themselves or by a group, and a webhook is told nothing of it.

`test/groups.test.ts` asks the addresses as five people for the groups, the rule of one page and the folders that only some change.

The mirror in git, the database and the model of the search by meaning hold the whole wiki. Whoever reads the disk of the installation reads all of it.

## The wiki of its people

The owner gives the wiki a name, a logo and a menu, each person marks favorites, and a document in `templates/` is where a new one starts.

```mermaid
flowchart LR
  owner([Owner]) -->|POST /api/settings| settings[settings.ts<br/>checks every value again]
  settings --> table[(settings<br/>name, logo, menu)]
  table -->|GET /api/me<br/>wiki: name, logo, menu| shell[The shell, once]
  table -->|GET /api/sign-in<br/>name, logo| signin[The sign-in page]
  table -->|GET /logo| image[The one image,<br/>as a visitor would read it]
  person([Person]) -->|POST /api/favorite| favorites[(favorites)]
  favorites -->|GET /api/favorites| shell
```

*   **Where it is kept.** The name, the logo and the menu are three rows of the table `settings`, which already held whether the wiki is public. The logo is the number of a document. The menu is JSON: each link has a label and either the number of a document or an outside address. A number and not a path, so a link and the logo follow a document that moves.
*   **The server checks every value again** (`Settings.save`), whatever the screen sent: the name has at most 60 characters; the logo is a live document of the kind image that no closed folder holds; the menu has at most 12 links, each with a label of 1 to 40 characters; a link names a document that exists, or an address that starts with `https://`, parses, and carries no user and no password. A value with any other scheme, such as `http:` or `javascript:`, is refused. Everything is kept or nothing is.
*   **The shell asks once.** `GET /api/me` carries `wiki`, with the name, the address of the logo and the menu as this reader may see it. A link to a document is left out when the reader's `View` does not see the document, or when it was deleted, so a closed folder is closed in the menu too. A visitor of a public wiki gets the same answer through its own view.
*   **The name and the logo are public by nature,** since the sign-in page shows them before a session exists. Nothing else of the wiki is. `GET /api/sign-in` gives the name and the address of the logo, never the menu.
*   **`GET /logo` gives one image and takes no name of a document,** so it cannot be asked for another. It reads the image through the `View` of a visitor, which is the rule of what may be public: no closed folder, whoever is named as its reader, no deleted document, and only the current version. It answers 404 otherwise, and the screens show the mark. The type comes from the extension, with `X-Content-Type-Options: nosniff` and a security policy that runs nothing. The version is in the address the screens use, `/logo?v=16`, and the answer carries an `ETag`, so a browser asks again and gets the new image when it changes:

    ```console
    $ curl -s http://127.0.0.1:4803/api/sign-in
    {"provider":false,"mail":false,"refused":"","name":"Payments handbook","logo":"/logo?v=16"}
    $ curl -s -i http://127.0.0.1:4803/logo
    HTTP/1.1 200 OK
    cache-control: no-cache
    content-security-policy: default-src 'none'; sandbox
    content-type: image/png
    etag: "16"
    referrer-policy: same-origin
    x-content-type-options: nosniff
    content-length: 2650
    ```

*   **Favorites** are rows of the table `favorites`, one for a person and a document. `GET /api/favorites` gives the numbers of the documents that the person marked, reads now and that are not deleted, and the sidebar finds them in the list of documents it already has. Only a person who signed in has them: the address refuses a visitor and an agent.
*   **A template needs nothing of the server.** It is a document whose path starts with `templates/`, and the screens find it in the list of documents, which the `View` of the reader already filtered. **New document** opens the editor with `?from=templates/Decision.md`; the editor reads the template as any document, replaces `{{title}}`, `{{date}}` and `{{author}}` (`apps/web/src/templates.ts`), and the new document is saved by the same save as every other. The address is honored only for a template of the same kind as the new document. `Wiki.upkeep` leaves the folder out of the documents that nothing links to.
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
*   **The page says whose wiki it is.** The name that the owner gave the wiki is in the title of the tab, in `og:site_name`, beside the logo at the top, and in the title of the feed. `public.ts` gets both from `Settings.brand`, read as a visitor reads, so a logo in a closed folder is the mark again. Without a name the wiki is "lonely-wiki".
*   **The text is drawn by `renderPage`,** the function that draws it for the screens, so HTML in a page is text here too. The server adds no script and the security policy does not change: `test/public.test.ts` counts the `<script` of the answer and compares the policy.
*   **A figure that needs a script is a link.** An embedded diagram or story is a line with its title, which leads to its document, and its kind. A block of code named `mermaid` is its source. A diagram of another kind [written in the text of the page](#a-diagram-in-the-text-of-a-page) is one quiet line that names its kind, and not its JSON or XML, in the Rust server. An image is an `<img>` that loads, and a file is its name with a link to download it. The screens draw the real figure when they start.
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

A conversation can be about [a passage of a page](#a-passage-of-a-page): its first comment keeps the words. A comment that names a person with `@` and their name tells that person (`mentions.ts`). A name has spaces, so a mention is the longest name of a person that fits after the `@`, whatever its case, and `mail@example.com` names nobody.

## A passage of a page

A highlight, and a conversation about some words, point at a passage. The passage is kept by its words (`quote`) and by the 32 characters before and after them (`prefix`, `suffix`), never by a position: a position is wrong after the first edit above it. This is the text quote selector of the Web Annotation model of the W3C.

```mermaid
flowchart LR
  page[The page, in Markdown] -->|renderPage| html[HTML]
  html -->|textOf, on the server| text1[Text, each run of white space one space]
  html -->|readText, in the browser| text2[The same text, with the place of each character]
  text2 -->|a selection| passage[quote, prefix, suffix]
  passage -->|locate| text1
  text1 -->|popular| many[What enough people highlighted]
  many -->|locate| text2
```

*   **One text on both sides.** The server takes the marks out of the HTML it drew (`textOf`), and the browser reads the text nodes of the page it shows (`readText`). What the screens add afterwards, a diagram in its place, is in neither. So words chosen in the browser are found on the server, which refuses a passage that is not in the page.
*   **Found again by its words.** `locate` looks for the quote, and when it is there more than once takes the place whose surroundings fit best. A passage whose words were edited is not found: the highlight stays with its owner and says so, and the conversation says that its words left the page.
*   **A highlight is for one person** (`highlights.ts`). The routes give a person only their own, with their notes. Two highlights of one person that overlap become one, with both notes.
*   **What many highlighted is computed on the server.** It places every highlight of the page in the text, counts the different people over each stretch, and gives the stretches that at least three people marked (`POPULAR_HIGHLIGHTS`), with how many. The browser never receives the highlight of another person. With a threshold of one, each highlight would be shown to all, so the least is two.
*   A person without access any more is not counted. A visitor and an agent highlight nothing, and a visitor is not told what people highlighted.
*   The marks are put into the page that is on the screen, around its text nodes, and taken out before they are put again. The page is not drawn again for them, which would restart every diagram in it.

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
| A comment | Whoever follows the document, the author of the comment it answers, and each person it names with `@`, following or not |

*   Never the person who did it, never an agent, and never someone about a folder they do not read. The list is filtered again when it is read, since a folder can be closed afterwards.
*   Whoever creates a document follows it. A change that creates more than 20 documents, such as an import, makes nobody follow them.
*   The notice is written after the change is saved. If writing it fails, the change stays saved and the error goes to the log.
*   **Email** (`mail.ts`) is off until the installation names a server. A notice waits five minutes for others, so ten saves are one message, in the language of the screens of the person. What the person read in the wiki meanwhile is not sent. A message that fails is tried again at the next turn, and **Upkeep** says why it failed. The same module sends the address of a new person and the address for someone who forgot the password, which works once and for half an hour.
*   The password of the server of email is in `SMTP_URL`, in the environment, and is never written to the log or to the database.

## What is counted

The screen of a document tells the server that it was opened (`POST /api/read`), and `reads.ts` adds one to the number of that document for that day. The table `reads` has a document, a day and a number, and nothing else.

*   **Never who.** No row says which person opened which document, so nobody, the owner included, can ask the wiki what a colleague read. To count a person once in half an hour, the server remembers in memory, and never writes, when each person opened each document last. A restart forgets it, and the next opening counts again.
*   **A person counts once in half an hour, a visitor every time, an agent never.** One visitor is not told from another, so a visitor who loads a page ten times counts ten times.
*   **The screen says it, not the address of the document.** `GET /api/document` is also asked by the editor and by each diagram of a page, which are not readings.
*   A number older than 400 days is deleted. The margin of a document and the upkeep read the last 30 and 90 days.
*   A visitor is not told the numbers.

The day by which a page is read again is the key `review` of its front matter (`packages/core/src/review.ts`). `wiki.ts` keeps it in `documents.review_on` when it saves the page, and refuses a value that is not a day of the calendar, so a typing mistake does not become a review that never comes. `upkeep` lists the pages whose day passed or comes within two weeks, and what nobody changed in a year and that no day covers. Both lists leave out the folders that the reader does not read. A document in `templates/` is in neither the list of what nobody changed nor the list of what nobody opened: a template is copied, not read.

## Several people in one text

Whoever opens the editor of a page, a Mermaid diagram or a story that exists enters the session of that document (`together.ts`). The text of a session is a Yjs document that the server and every browser in it hold, and that the connections keep the same ([decision record 10](decisions/0010-people-write-one-text-through-yjs.md)).

```mermaid
sequenceDiagram
  participant Eva as Eva's editor
  participant Wiki as together.ts
  participant Bia as Bia's editor
  participant Db as The wiki (wiki.ts)
  Eva->>Wiki: WebSocket /api/together?path=…
  Wiki->>Db: read the document as Eva reads it
  Wiki-->>Eva: hello (the base revision), then the text
  Bia->>Wiki: WebSocket /api/together?path=…
  Wiki-->>Bia: hello, then the text as it is now
  Eva->>Wiki: an edit
  Wiki-->>Bia: the same edit
  Bia->>Wiki: POST /api/together/save (publish, the message)
  Wiki->>Db: a change by Bia, with the text of the server and the base
  Wiki-->>Eva: base (the new revision, by Bia)
  Wiki-->>Bia: base
```

*   **A connection is checked as a request is, once more.** It is not a request of the API, so `admit` applies the rules itself: the session of a person (an agent proposes a change and enters no session), a role that writes, a document that this person reads through `View`, and an `Origin` that is the wiki itself, since a browser sends the cookie on a WebSocket from any site. Every minute the wiki asks again whether each person may still write the document, and closes the connection of whoever may not, so a folder closed meanwhile is closed here too.
*   **A cursor carries the name of who signed in.** Each browser says where its cursor is and under which name. The server reads that name and closes a connection that gives another, or that speaks for the cursor of someone else.
*   **A session is in memory.** It starts from the current revision when the first person arrives. It ends when the last one closes the editor or its tab, or a minute after the last connection dropped. Nothing of it is in the database. A session takes 20 connections, and one more writes alone.
*   **Saving is a change of the wiki** (`POST /api/together/save`). The browser says which words it has (the state vector of its copy), the server waits for them, at most three seconds, and submits the text that it holds as a change by that person through `View.submit`, with the base of the session. So the rules of a change all hold: closed folders, folders that only some change, the role, the compiler of a story. After a publication the base of the session is the new revision, and everyone in it is told.
*   **A version from outside is joined by `merge.ts`, as for a person alone.** When the wiki joins the two, the published text is not the text of the session. The server then writes the difference into the text of the session as an edit over the text that it saved, so the join lands in the right place whatever was written during the save.
*   **Coming back never writes the page twice.** The start of a session is a Yjs document made from the revision alone, the same bytes each time (`seeded`). A browser that lost its connection returns with its copy, which started from those bytes, and Yjs sees the same start. A browser whose copy started from another revision is told that the session ended. It keeps its text and saves alone, with the base it had, and the wiki joins the versions.
*   **Without a session the editor works as before.** When the connection does not open in four seconds, the person writes alone and saves through `POST /api/changes`.

`test/together.test.ts` opens real connections to a real server for each of these rules.

**In the Rust server** the same sessions are `crates/server/src/together/`, with the document of `yrs` where `together.ts` has the one of `yjs`. A browser cannot tell the two apart: the frames that it receives are the same bytes. Four things are the module's own, because `yrs` does not do them as `yjs` does. It counts the places of a text in UTF-16, as a browser does. It keeps the cursors by the rules of `y-protocols` itself. It does not save while an update waits for another one that never came, since the text of `yrs` lacks those words. And it closes the one connection whose bytes make `yrs` panic, so the session and the server go on. A connection that the wiki told to leave is not read again, and a number that `lib0` reads as Infinity closes the connection, where it stops the Node server. `crates/server/tests/together.rs` holds the thirteen tests of `together.test.ts` and these rules. [The server in Rust](server-in-rust.md#writing-together) has what was measured.

## Two edits at the same time

Every edit carries the revision its author read. When the document is at another one, `merge.ts` compares both versions with the one they started from, line by line:

*   Changes in different places both stay. The joined text is examined as any other, so a story whose halves do not fit is still refused by the compiler.
*   Changes of the same lines, or of lines side by side, are refused, unless they are identical. The editor shows what the other person changed and keeps the text being written.
*   A drawing is never joined. It is one structure, and half of each version would be neither. A move goes with any content. In the Rust server the same holds for a drawing written in the text of a page: two edits of the page are joined, and the join is refused when it holds a drawing of Excalidraw, draw.io or BPMN that neither version has.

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
| ` ```excalidraw `, ` ```drawio `, ` ```bpmn `, ` ```lonely-chart ` | [A diagram of that kind](#a-diagram-in-the-text-of-a-page) | The viewer of the kind, in the browser. The Rust server only |

*   **Code** is colored only when the block names a language that highlight.js knows. A block with no name or an unknown one stays plain: a guess would color text wrongly. The colors are four tokens of the wiki, light and dark.
*   **A formula** is drawn by the server with the same KaTeX whose styles and fonts the screens load, and a test keeps the two versions equal: another version names its classes differently and the indexes fall out of place. `$5 and $10` is not a formula, since a formula does not close before a digit. A wrong formula is shown in the color of an error. KaTeX trusts no input, so a command that would write a link or HTML is refused.
*   **A note** gets anchors of its own in each text, so a comment under a page does not answer to the numbers of the page.
*   **A box of a task** cannot be changed on the page: a page changes by a new version.

**In the Rust server** the same text gives the same HTML, byte for byte, by another road ([decision 13](decisions/0013-three-libraries-run-in-an-interpreter-inside-the-server.md)). The Markdown is read and written in Rust, by a port of markdown-it and of the rules above (`crates/server/src/markdown/`). highlight.js and KaTeX are JavaScript and stay so: they run in an interpreter inside the server (`crates/server/src/engine/`), in the versions of the table, with no Node. Each has an interpreter of its own, loaded when a page first needs it, a limit of time and of memory for each call, and its answers kept, so a page that was drawn once is drawn again without it. Past a limit a block of code is shown without colors and a formula as a wrong formula. [The server in Rust](server-in-rust.md#the-pages) has the proof and the figures.

## The visual editor of a page

A page is edited in one CodeMirror editor that holds one text, the Markdown that is saved. The visual mode is a way of showing that text, not another document: it draws over the characters and never rewrites them ([decision 9](decisions/0009-the-visual-editor-is-a-view-of-the-same-markdown.md)).

```mermaid
flowchart LR
  keys([Typing, the toolbar,<br/>a box of a task]) -->|changes of a range| text[The text of the page<br/>Markdown, one document]
  text --> tree[Syntax tree<br/>@lezer/markdown with pageGrammar]
  tree --> pieces[pieces.ts<br/>what to hide, dress and draw]
  caret([The caret]) --> pieces
  pieces --> decorations[Decorations and widgets<br/>live.ts]
  decorations -->|compartment filled| visual[Visual mode]
  text -->|compartment empty| markdown[Markdown mode]
  text --> saved[(Saved, compared,<br/>previewed)]
```

| File of `apps/web/src/visual` | What it holds |
|---|---|
| `marks.ts` | What the wiki adds to Markdown: `[[links]]`, `![[embeds]]`, formulas and the properties at the top, each found by a small function, and `pageGrammar`, which gives them to the parser |
| `pieces.ts` | For a text and a caret, the list of what the visual mode hides, dresses and draws. It touches no screen |
| `live.ts` | The pieces as decorations of CodeMirror, the widgets (a box, a rule, a formula, a table, a figure), the look of a page, the keys, and the compartment of the mode |
| `blocks-field.ts`, `diagrams.ts` | The diagrams written in the text, read once for each text by the rule of `packages/core`; the figure of a block in the visual mode, the line over a block and its fold in the Markdown; and the block that someone draws, followed while others write |
| `commands.ts` | What the toolbar does, each command a function from the state of the editor to a change |
| `toolbar.tsx`, `link-panel.tsx`, `keys.ts` | The toolbar, the panel of a link and the shortcuts |
| `mode.tsx`, `figures.ts`, `handle.ts` | The choice of the mode, kept by the browser; what an embed shows; and what the editor gives to the toolbar |

*   **One grammar for both modes.** `@lezer/markdown` reads tables, tasks and struck words, and `pageGrammar` adds four nodes: `WikiLink`, `Embed`, `Formula` and `FormulaBlock`. They are found by the parser, so one inside a span or a block of code is not a link or a formula, and `$a*b$ and $c*d$` is two formulas and not slanted words. The functions follow the rules of the server: the pattern of a link of `packages/core`, and the rules of `@vscode/markdown-it-katex` for where a formula opens and closes. The properties at the top are found by lines, with the pattern of the server, and everything before their end is left as written.
*   **The pieces are data.** `pieces(state, figures)` walks the tree once and answers hides, marks, lines, widgets and what is drawn after a place. `apps/web/test/visual.test.ts` reads the list and prints the text as a person sees it, so the tests need no browser.
*   **One rule for the source.** A mark is hidden unless the caret or the selection touches what it belongs to, ends included. The caret is then never beside a hidden character, and the editor needs no rule about ranges that the caret jumps over.
*   **The decorations are in a state field.** A table and a formula of a block replace whole lines, which CodeMirror accepts only from a field. The field is built again when the text, the selection or the tree changes. That walks the whole page: 1.1 ms for 35,000 characters and 4.5 ms for 173,500, measured in the tests.
*   **The mode is a compartment.** `showVisual` fills or empties one compartment, which holds the decorations, the look of a page and an empty set of colors. The editor is not built again and its text is not replaced, so the caret and the history of undo cross the switch. A text that several people write at once ([decision 10](decisions/0010-people-write-one-text-through-yjs.md)) is still one text: both modes show it, each person chooses a mode, and what the toolbar writes reaches the others as typing does. The setup of the editor, with its history, is outside the compartment. The line numbers are hidden by the look, not removed.
*   **A command is a function.** `toggleInline`, `setHeading`, `toggleBlock`, `toggleCode`, `toggleTask`, `insertTable`, `insertRule`, `writeLink` and `removeLink` take the state and answer a transaction with changes of a range, or nothing when there is nothing to do. `formatsAt` says which formats the caret is in, for the pressed buttons. None reads or writes the whole text.
*   **What an embed shows** is found in the browser with the `Resolver` of `packages/core`, the one that the server uses, over the list of documents that the screens already have. A picture is asked at `/raw/<revision>`, and a file that waits to be saved is drawn from its bytes. Nothing comes from another server, and the security policy is the same as before.
*   **A formula** is drawn by the KaTeX that the screens already load the styles of, with the options of the server, so the editor shows what the page will. Its script arrives with the first formula.
*   **The toolbar is a chunk of its own**, loaded with the editor. The first load of the screens grew by 5.5 kB, the icons and the choice of the mode.
*   **The toolbar learns of the editor** through a handle that tells when it is filled, since the editor arrives after the first drawing, and through one listener of the editor for the caret.

## A story over the drawings of the wiki

A story of lonely-chart can show a BPMN process, an Excalidraw sketch, a draw.io diagram, a Mermaid diagram or an image that is another document of the wiki, and tell it part by part. It names the file as the compiler asks: a path from its own folder that stays inside it, `source: authorization.bpmn`.

*   `filesOfStory` finds those names in both spellings, `.lcl` and `.lcl.xml`. Each one is a link with the relation `draws`, so the drawing shows which stories use it.
*   To build, the server gives the compiler the story and those documents in a folder of their own. The name is resolved as a link is, so a drawing that moved is still found under its former path.
*   The build is kept under a hash of the story and of its files. A new version of the drawing is drawn at the next reading.
*   A change to a drawing builds the stories that show it, and warns when one would stop playing. It warns and does not refuse: the drawing is right by itself, and whoever edits it may not be who tells the story.
*   lonely-chart tells a flowchart or a sequence diagram of Mermaid. The diagram alone, of any kind, is drawn by Mermaid itself.
*   A story written in the text of a page is built the same way, from the folder of the page, and a change to a drawing warns for it too. A drawing written in a page has no name, so no story tells it.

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
*   **The Rust server asks the same Mermaid,** the version that the screens draw with, in the interpreter of JavaScript inside it ([decision 13](decisions/0013-three-libraries-run-in-an-interpreter-inside-the-server.md)), and gives the same words. A check that takes more than 3 s or 128 MiB is stopped, and answers that the diagram is too large to check.
*   **A block in a page** becomes an empty place in the HTML that carries the text, and the screens draw it there. It has no versions of its own and no page of its own: it changes with the page. A diagram that several pages show is a document, embedded with `![[name.mmd]]`. The other kinds are written in a page the same way ([a diagram in the text of a page](#a-diagram-in-the-text-of-a-page)).
*   **What is drawn carries no script.** Mermaid writes a label as text, so HTML in it is shown as written. A link of a diagram goes to a web address or to a path, and any other is left out. The text of a diagram cannot loosen this: only the wiki sets the level of trust. The policy of the wiki, which runs no script written in a page, stands behind it.
*   **The room decides the layout.** The screens tell Mermaid the width of the place, and a flowchart or a state diagram is laid out for it. A sequence diagram or a gantt chart keeps its form and is made smaller.
*   **Links.** `[[ ]]` is a shape in Mermaid, so a link to a page goes in a comment: `%% [[Page]]`. In a block of a page it is a link of the page.

## A diagram in the text of a page

A diagram of any kind is a document, or a block in the text of a page named by its kind: ` ```mermaid `, ` ```excalidraw `, ` ```drawio `, ` ```bpmn ` or ` ```lonely-chart ` ([decision 14](decisions/0014-a-diagram-of-any-kind-is-written-in-the-text-of-a-page.md)). The block holds the diagram in its own format, as text: JSON, XML or LCL. It has no name, no versions and no page of its own: it is text of the page, and changes with it. This is built in the Rust server. In the Node server, which the Rust server replaces, a block of a kind other than Mermaid is code.

```mermaid
flowchart TD
  page[Text of the page] --> rule[One rule finds the blocks]
  rule --> links[Links and words of the page]
  rule --> check[Check of each kind: a warning]
  rule --> place[HTML: an empty place with the kind and the text]
  place --> screens[Screens: the viewer of the kind draws it]
  screens --> edit[Edit: the editor of the kind, over the page]
  edit -->|the block replaced| change[A change of the page]
  change --> page
```

*   **One rule finds a block and writes one.** `packages/core/src/blocks.ts` and `crates/core/src/blocks.rs` hold it: `diagramBlocks` answers the kind, the content, the place and the line of each block of a page, and `diagramBlock` writes a block from a kind and a content. A block is a fenced block of code whose opening fence starts at the first column of a line, outside every other block, and whose first word is a kind, in any case. The fence is backticks or tildes, and a block that is not closed runs to the end of the page. A fence inside a list or a quotation, or with spaces before it, stays code, and so does a block named `lcl`. The writer makes the fence longer than any run of backticks that starts a line of the content. Both sides read the 401 cases of `fixtures/core/blocks.json`, so the browser and the server never disagree about where a block is.
*   **What a diagram links and says is the page's.** `extract` reads each block as it reads a document of that kind. Its links are links of the page: a `[[link]]` in a label, the files that a story names (with the relation `draws`), a `%% [[Page]]` of Mermaid. They are listed in the links back, drawn in the graph and rewritten when their target moves. The search reads the words of the diagram in the place of its JSON or XML. The text of a Mermaid block stays as written. The passage under a result of the search, and under a document close to what is written, is read from the text of the page without its drawings of Excalidraw, draw.io and BPMN, so a page found by a label of a drawing shows its own words, and not the JSON around the label.
*   **A wrong block is a warning.** At each change the server checks each block as it checks a document of that kind, and a problem is a warning of the change that names the kind and the line: "The BPMN process at line 12 of this page cannot be drawn." The page is saved, since it is still a page. A story is compiled with the files it names, found from the folder of the page, and a change to a drawing that a story of a page shows warns that the story would stop playing. A change builds the first 20 stories of a page and says, in a warning, that the others are not checked, so that one request cannot start builds without an end.
*   **The server draws a place, and the screens draw the diagram.** A block becomes `<div class="diagram-block" data-kind="…" data-block="…" data-source="…">`, empty, with the text escaped in the attribute and the number of the block among the blocks of the page. A Mermaid block is the same bytes as before. `body.tsx` gives each place to the viewer of its kind, the component that draws a document of that kind, and puts under it the line of an embedded figure: the kind, and **Edit** for whoever may propose. A comment under a page draws only Mermaid.
*   **Editing where the page is read is a change of the page.** **Edit** opens the editor of the kind over the page (`diagrams/block-edit.tsx`): the canvas, or the text beside its drawing for Mermaid and a story. Saving sends the text of the page with that block replaced, through `POST /api/changes`, with the revision that the person read. When the page changed meanwhile, the wiki joins the two as it joins any two edits. When it cannot, the dialog looks for the block in the page as it is now and says which of three things happened: the page changed elsewhere, someone changed this diagram, or the diagram is gone.
*   **In the editor of a page a block is drawn, not read.** The visual mode shows a block as its figure with **Edit** and **Remove**, and never as its source. The Markdown shows a line over each block, with its kind, its lines and its size, **Edit**, and **Show the text** or **Hide the text**, and folds a block of more than 20 lines or 2,000 characters. **Done** in the editor of a kind writes the block as one change of the text.
*   **One change for the people who write together.** A block replaced is one edit of the Yjs text, so nobody sees half a drawing. The editor follows the block that is being drawn through what the others write (`blocks-field.ts`). When someone else changed that block meanwhile, **Done** asks which drawing stays. When they removed it, the drawing goes where the block stood. A block is removed by its exact place, and not as the difference of two texts, so that a block beside one that begins with the same words is not taken for it.
*   **A story of a page for a visitor.** A person who is signed in sends the text of the story to `POST /api/story`, as for a story document. A visitor of a public wiki asks `GET /api/story?path=<page>&block=<number>`, and the server takes the text from the published page, so a visitor never gives the wiki a text to compile. The rights are those of the page.
*   **Sizes.** A page has 8 MiB at most, with its diagrams. The screens refuse to write in a page a diagram of more than 1 MiB, because a session of writing together takes one change in a message of 2 MiB at most, and they say to draw it as a document of its own.
*   **Without draw.io** a draw.io block is kept and searched and not drawn, as a draw.io document is, and the form that inserts a diagram says so.

`crates/core/tests/` and `packages/core/test/` hold the rule, `crates/server/tests/blocks.rs` and `markdown.rs` what the server does with a block, and `apps/web/test/blocks.test.ts` and `visual.test.ts` what the screens do, without a browser.

## What the wiki suggests while a page is written

The panel **Suggestions** of the editor of a page has four lists, and three places make them ([decision 11](decisions/0011-suggestions-are-rules-and-papers-come-from-crossref.md)). No language model reads the text.

```mermaid
flowchart LR
  text["The text in the editor"] -->|"half a second after a pause"| rules["suggest.ts, in the browser"]
  rules --> links["Could be links"]
  rules --> places["To look at again"]
  text -->|"the paragraph of the cursor"| related["POST /api/related"]
  related -->|"keywords, then the index"| close["Close to what you write"]
  person["A press on Search"] --> sources["GET /api/sources"]
  sources -->|"the words only"| crossref[("Crossref")]
  sources --> papers["Papers"]
```

The boxes at the right are the lists of the panel. Crossref is the only part outside the wiki, and only a press reaches it.

**In the browser** (`packages/core/src/suggest.ts`). `mentions` strikes out of the text what is not prose (the properties, code, formulas, links, addresses, headings, the notes at the foot), folds it to lower case without accents, and looks for every title and file name that finds one document and only one. The longest name wins, a name of fewer than four letters is left, and a document that the page links to already is not offered again. `advice` reads the same prose for what a reader would stumble on. Each finding has its place in the text, so a press replaces or selects exactly those characters. The functions read no file and parse no YAML, since they run at every pause.

**The close documents** (`apps/server/src/related.ts`, `Wiki.related`). `keywords` takes the words of a paragraph that are not in every text, the most written first, twelve at most. The index of the search is then asked for any of them, where the search of the screens asks for all. The order is how many of the words a document has, then the rank of the index: a page with four of the words is closer than one whose title is one of them. The page itself and the templates are left out, and so is what the reader may not read. Only who may propose asks.

**Papers** (`apps/server/src/sources.ts`). Off unless the installation sets `SOURCES=crossref`. The server asks `api.crossref.org/works` with the words of the question, five works, and the six fields it reads. The request carries no cookie, no address of the wiki and no name of a person. The browser never talks to Crossref, so the rule that the screens load nothing from another server holds.

**A citation** (`apps/web/src/cite.ts`) is a note at the foot of the page, which the Markdown of the wiki already draws. Citing a work that the page cites already reuses its note.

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
| The answer of Crossref | Read as data and never shown as HTML. A title loses its tags and the marks that mean something in a page, an identifier must have the form of a DOI, and each field has a most length. A redirect is refused, and the wiki waits eight seconds at most |
| HTML in a page | Shown as text. The security policy of the screens also refuses inline scripts |
| The text of a diagram written in a page, which any author of the page writes | The server writes it into an attribute, escaped, and the screens read it as a string and never as HTML. It is drawn by the viewer of its kind, as a document of that kind is: Mermaid writes labels as text, the SVG of Excalidraw loses every link that is not a page or a web address, bpmn-js draws shapes and text, draw.io draws in its own frame on its own address, and a story plays in an isolated frame. The security policy allows scripts only from the wiki |
| A file that says it is a PDF and is HTML, or a script | Its first bytes must be those of its format, and it is only ever given as a download, with a type the browser may not guess again |
| A story, which runs its own script | An isolated frame with an origin of its own: no cookie, no access to the wiki |
| XML with entities, and compressed draw.io pages that grow without end | Refused before parsing; 16 MiB at most |
| Someone who guesses passwords | scrypt makes each try slow, and after ten wrong ones for an email it waits for the quarter of an hour to end. A wrong password and an unknown email get the same answer |
| An address the owner named as a webhook | It gets no content of a document and nothing of a closed folder. The wiki follows no redirect from it and waits 10 seconds at most |
| A page of another site that opens a connection to write a text | The browser sends the cookie on a WebSocket from any site, so the wiki reads `Origin` and refuses one that is not its own address |
| A browser that writes under the name of another person | The server reads the name on each cursor and closes a connection whose name is not the one that signed in |
| Someone whose access was taken away while writing | Every minute the wiki asks again whether each person in a session may write the document, and closes the connection of whoever may not. A save is checked as any change is |
| Someone who learned a password | With a second factor, the password gives a ticket for the code and no session. No address of the API answers to the ticket except the one that takes the code |
| Someone who guesses the six digits | Ten wrong codes for a person, then the tries wait for the quarter of an hour to end. A code passes once |
| Someone who reads the email of a person | The address for a forgotten password asks for the code too, and changes nothing before it |
| A browser left open | Turning the second factor on or off asks for the password again, and turning it off or making new recovery codes asks for a code |
| A title, a name or a message that goes into the head of a page, the sitemap or the feed | Escaped where it is written, and the characters that XML refuses are left out. A test parses the sitemap and the feed |
| A crawler, or anyone who asks for a page without scripts | Gets what a visitor reads, whoever asks, and the plain shell for everything else. `robots.txt` only asks; the `View` is what refuses |
| A write from another site | The cookie is `SameSite=Strict`, and the API checks the origin |
| An address that the owner put in the menu | Only `https://`, checked by the server and again by the screen, so no link runs a script. It opens in a new tab that cannot reach the wiki and is not told which page it came from |
| Someone without a session who asks for the logo | The address names no document. It gives the one image that the owner chose, read as a visitor reads, so never from a closed folder, and with a type the browser may not guess again |
| A page that gives orders to an agent | The agent is told that documents are information. What really limits it is its role: it proposes, and a person decides |

A frame in a column of text asks for the embedded player, with `&embed`: the stage over one line of controls. It came to lonely-chart on 2026-12-16. An older build ignores the word and shows the whole player, cut in a narrow frame.

Opening a page asks nothing of another server. The security policy blocks it, so an image at an outside address does not load.
