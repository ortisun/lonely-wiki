# The server in Rust

The server of the wiki is being written again in Rust ([decision 12](decisions/0012-the-server-is-written-in-rust.md)). This page says what is built, how to build, run and test it, which crates it uses, and how the rest is ported. It is the page to read for the state of the work.

**The Node server still runs the wiki.** `pnpm start`, `pnpm example`, the installation of [Put the wiki online](online.md) and every other page of `docs/` describe the Node server in `apps/server`. Nothing of it changes until the Rust server passes the same tests.

## What is built

The first stage, the foundation that every other module stands on, the modules of the second stage that speak to other servers or take a text and give a text, the notices and the email, the two central modules: `wiki`, which keeps the documents and their history, and `view`, which is the wiki as one person may see it, and the pages: the Markdown of a page drawn as HTML, and the check of a Mermaid diagram. On `wiki` and `view` stands `together`, the sessions in which several people write one text. On all of them stand `mcp`, the layer for agents, and `shell`, the four addresses that join several modules. Every flag of `main.ts` is built. No module is left.

*   **`crates/core`, complete.** What a document says, by kind: `kinds`, `paths`, `links`, `extract`, `passages`, `review` and `suggest`, as `packages/core` has them. It reads no file, no database and no network. It also holds what the rules need and JavaScript gave for free: `js` (how JavaScript compares, cuts and writes text, and writes JSON), `xml` (the reader of draw.io and BPMN) and `yaml` (the front matter of a page).
*   **`crates/server`, the base.** The table says what each file ports.

| File of `crates/server/src` | What it ports | What it holds |
|---|---|---|
| `config.rs` | `config.ts` | What the installation says, from the same variables |
| `errors.rs` | `errors.ts`, and the handling of errors in `app.ts` | One error type, with the status and the JSON of each kind |
| `db.rs`, `migrations.rs` | `db.ts` | The pool, the transactions, the migrations, and a row as JSON |
| `passwords.rs` | `passwords.ts` | The fingerprint of a password, and the brake on guessing |
| `second_factor.rs` | `second-factor.ts` | The codes of an authenticator app, its address, the QR code and the recovery codes |
| `principals/mod.rs` | `principals.ts` | Who has access: tokens, sessions, tickets, roles, groups and the rules of folders |
| `principals/routes.rs` | The addresses of `app.ts` that only need the principals | Sign in and out, the account, the second factor, **Access**, visitors, groups and rules |
| `auth.rs` | The middleware of `app.ts` | Where a write comes from, who asks, and the cookies |
| `input.rs` | What `zod` does in `app.ts` | The shape of a body, with the same words when it is wrong |
| `app.rs`, `web.rs`, `reply.rs` | `createApp` of `app.ts` | The headers, the limit of a body, `/health`, the files of the screens, and how an answer is written |
| `state.rs`, `events.rs` | What `main.ts` and `app.ts` wire together | What the handlers share, and what one module tells the others |
| `main.rs` | `main.ts` | The program `lonely-wiki` |
| `fetch.rs` | `fetch` of Node, as the five modules below use it | One way to ask another server: the time it may take, how much of the answer is read, and what happens when it sends the wiki elsewhere |
| `webhooks.rs` | `webhooks.ts` | The addresses that the wiki tells when something happens, and `/api/webhooks` |
| `sources.rs` | `sources.ts` | The papers of Crossref, and `GET /api/sources` |
| `store.rs` | `store.ts` | The bucket that keeps images and files, with the signature of S3 |
| `meaning.rs` | `meaning.ts` | The search by meaning: the passages, the model, and what is close to a question, at `GET /api/close` |
| `oidc.rs` | `oidc.ts` | Sign-in with an identity provider, `GET /api/oidc/start` and `GET /api/oidc/callback` |
| `markdown/` | `markdown.ts`, and markdown-it with its plugins | The text of a page as HTML, its headings, its first words and its diagrams ([the pages](#the-pages)). `POST /api/preview` |
| `mermaid.rs` | `mermaid.ts` | What is wrong with a Mermaid diagram |
| `engine/` | Nothing: Node ran the libraries itself | The interpreter of JavaScript that colors code, draws formulas and checks a diagram ([decision 13](decisions/0013-three-libraries-run-in-an-interpreter-inside-the-server.md)) |

Started, the Rust server answers `/health`, signs people in with a token, a password, a second factor and an identity provider, keeps accounts, gives and takes access, keeps groups and the rules of folders, keeps the addresses of webhooks and tests one when asked, and asks Crossref for papers. It sends the files of the built screens. It keeps the documents: a person or an agent checks, publishes and proposes changes, a person approves, rejects and restores, and everyone reads the list, the history, the versions, the search, the graph, the stories and the export that their role, their groups and the rules of folders allow. A change that is published tells who follows, the email, the webhooks, the search by meaning and the storage of files, as in the Node server. It sends email when the installation names a server: the address of a new person, an address for who forgot the password, and, each minute, what gathered for who follows something. **The screens work with it**: they ask `/api/sign-in` and `/api/me` first and read a page at `/api/document`, and `shell.rs` answers the three, with `/api/upkeep`. [The screens on the Rust server](#the-screens-on-the-rust-server) says what was done in a browser and what it showed. A text that is being written is drawn at `POST /api/preview`, a Mermaid diagram is checked before it is saved, and the page that a reader opens is drawn by `GET /api/document`.

The second stage: the modules that need only the foundation. The six that speak to no other server are built. Each takes a text and gives a text. Five have their cases in `fixtures/server/`, written by the TypeScript and read by both, and the texts of the sixth, the guides, are written from the TypeScript ([the tests](#the-tests)).

| File of `crates/server/src` | What it ports | What it holds |
|---|---|---|
| `merge.rs` | `merge.ts` | Two edits of one text, joined, or refused when they meet. It compares the lines as the package `diff` does |
| `related.rs` | `related.ts` | The words that carry the subject of a text, which the wiki searches for |
| `mentions.rs` | `mentions.ts` | Who a comment names with `@`, and the marks around each name in its HTML |
| `guides.rs`, `guides/texts.rs` | `guides.ts` | How each kind of document is written, with an example. `node tools/guides.mjs` writes the texts from the TypeScript |
| `files.rs` | `files.ts` | The bytes of a document, and every document in one zip |
| `stories.rs` | `stories.ts` | The command line of lonely-chart: what it runs with, its limits of time and of output, and the pages it built |

**Four of the six answer an address.** `GET /render/{hash}` of `stories` sends the page of a story that was built, with the headers that give it an origin of its own. `POST /api/related` of `related`, `GET` and `POST /api/story` of `stories` and `GET /api/export` of `files` read documents through the view of who asks. The server also says at its start when it finds no command line of lonely-chart, as the Node server does.

Two modules of the later groups are built before `wiki`, because what they keep is their own tables and what `wiki` tells them is small: which change, and whether it was proposed, published or refused.

| File of `crates/server/src` | What it ports | What it holds |
|---|---|---|
| `notices.rs` | `notices.ts` | Who follows a document, a folder or the whole wiki, what each person is told when a change or a comment comes, and what was read. `GET /api/notices`, `POST /api/notices/read`, `GET /api/following` and `POST /api/follow` |
| `mail.rs` | `mail.ts` | The three messages of the wiki, in English and in Portuguese, the turn that sends what gathered, and a message that leaves over SMTP. `POST /api/forgot` |

The two central modules, built on all of the above.

| File of `crates/server/src` | What it ports | What it holds |
|---|---|---|
| `wiki/mod.rs` | The half of `wiki.ts` that reads | The list, a document by its path or by a path that it had, the links, the history, a revision, the search, the documents close to a text, the graph, what the wiki lacks, and the story of a document with the drawings that it names |
| `wiki/changes.rs` | The half of `wiki.ts` that writes | What an edit does and what stops it, a change that is published or proposed, a proposal that is approved over what changed meanwhile, rejected, a revision that is restored, the changes and one change as a reader may see them. It is the only code that writes a document |
| `view.rs` | `view.ts`, and the addresses of `app.ts` that need only `wiki` and a view | `View`, which a handler takes as an argument where the TypeScript calls `c.get("view")`: every reading without what the person may not read, and every writing with the rights of the person. `GET /api/documents`, `/api/history`, `/api/revisions/{id}`, `/api/search`, `/api/graph`, `/api/changes`, `/api/changes/{id}` and `/raw/{revision}`, and `POST /api/changes`, `/api/check`, `/api/revisions/{id}/restore`, `/api/changes/{id}/approve` and `/api/changes/{id}/reject` |

`wiki` calls `events::changed` and `events::published` where the TypeScript calls `onChange` and `onPublished`, so a change tells the notices, the email, the webhooks, the mirror and the search by meaning. A new comment calls `events::commented`, which tells the notices, the email and the webhooks. One thing waits inside what is built:

*   **A Mermaid diagram is checked** as `wiki.ts` checks it: `Wiki::mermaid_problems` in `wiki/changes.rs` asks `mermaid` of a `.mmd` document, which is refused when it does not draw, and of each diagram that `markdown` finds in a page, which is saved with a warning. This is built, and is here because it is the one place where `wiki` meets the interpreter.

It draws a page: `markdown::render_page`, `words_of` and `mermaid_of` answer what `renderPage`, `wordsOf` and `mermaidOf` answer, and `mermaid::mermaid_problem` what `mermaidProblem` answers. Six things call them: `GET /api/document`, `POST /api/preview`, the check of a change, the comments, the highlights and the public pages.

Three modules of group D are built on `view`. A person marks the documents to keep at the top of the sidebar, the wiki counts how many times a document was opened and never who opened it, and the owner gives the wiki its name, its logo and its menu.

| File of `crates/server/src` | What it ports | What it holds |
|---|---|---|
| `favorites.rs` | `favorites.ts` | The mark of one person on one document. `GET /api/favorites` and `POST /api/favorite` |
| `reads.rs` | `reads.ts` | A number for a document and a day. Who opened what in the last half hour is in memory only, so that a person counts once, and is never written. `POST /api/read` |
| `settings.rs` | `settings.ts` | The name, the logo and the menu: each value checked again when the owner saves, the logo sent only as a visitor would see it, and the menu without the links to what a reader does not read. `GET /logo`, and `GET` and `POST /api/settings` |

Four answers of these modules are shown by the addresses of `shell`: `Reads::of` and `Reads::summary` by `/api/document` and `/api/upkeep`, and `Settings::brand` and `Settings::shown` by `/api/sign-in` and `/api/me`.

Two modules that need only `wiki`. Neither answers an address.

| File of `crates/server/src` | What it ports | What it holds |
|---|---|---|
| `mirror.rs` | `mirror.ts` | With `WIKI_MIRROR`, each published change as a commit of git in a folder of its own, by its author, on its day, and a push with `WIKI_MIRROR_PUSH=1`. It runs the program `git`, never through a shell, with what a person wrote on the input of the command. `mirror::problem` is what `GET /api/upkeep` shows |
| `example.rs` | `example.ts` | The 15 files of `examples/payments`, kept in the program, and `fill`, which writes them into an empty wiki and leaves one proposal of an agent. The flag `--example` calls it ([the flags](#the-flags)) |

The same changes give the same commits in both servers, down to the names that git gives them. Two things show it. `crates/server/tests/mirror.rs` lives the changes of `tests/node/example.json` again and expects the commits that `mirror.ts` wrote. And `node tools/compare/mirror.mjs` sends 35 changes to both servers, each with a mirror folder of its own, and compares the commits, every command of git that each server ran, and what each says when its mirror fails ([the tests](#the-tests)).

Three modules that draw a page. A person marks passages of a page, for that person alone. People and agents comment on a document and on a passage of it. And a public wiki gives each document to whoever runs no script: a search engine, a reader of feeds, a browser with scripts turned off.

| File of `crates/server/src` | What it ports | What it holds |
|---|---|---|
| `highlights.rs` | `highlights.ts` | The text of a page as a reader sees it, a passage in it, the highlights of one person with their notes, and the passages that several people marked, with a number and never a name. `GET` and `POST /api/highlights`, and `POST` and `DELETE /api/highlights/{id}` |
| `comments.rs` | `comments.ts` | The conversations of a document: a comment, its answers, the passage that the first one is about, who resolves and who removes. The text of a comment is drawn as a page is, with the people it names marked. `GET` and `POST /api/comments`, `POST /api/comments/{id}/resolve` and `DELETE /api/comments/{id}` |
| `public.rs` | `public.ts` | The page of a document inside the page of the screens, with its title, its description, its address and its text, in English or in Portuguese, which `web` sends for `/` and `/w/...` of a public wiki. `GET /robots.txt`, `/sitemap.xml` and `/feed.xml` |

A highlight is read, changed and removed only by the person who made it: `tests/highlights.rs` tries each address as another person, as the owner, as an agent, as a visitor of a public wiki and as a reader whose folder was closed. Raw HTML in a comment stays text: `tests/comments.rs` writes 35 texts made to break out of a comment and reads each answer tag by tag: no tag and no attribute but those of the Markdown of the wiki. `pnpm compare comments` writes 56, and both servers draw each one the same. Every value that a person wrote and that `public` puts in HTML or XML outside the text of a page goes through `public::text`: the title, the path and each part of it, the name of the wiki, the name of who wrote, the words of a diagram and the message of a change. `tests/public.rs` writes `</title>`, `"><script>`, `</script>`, U+2028 and a control character in a title, a path, the name of an agent and the message of a change, and the marks of HTML in the name of the wiki, which the settings keep without such characters, and looks at each place, and `fixtures/server/public.json` holds the bytes that the Node server answered for 184 addresses of such a wiki. The TypeScript lets none of them through.

`Comments::open` is what `/api/upkeep` shows of the open conversations. The tools `upkeep` and `highlighted` of `/mcp` ask it and `Highlights::shared`.

Writing together, built on `view` and `wiki`. [Writing together](#writing-together) says how it was shown that a browser and `yrs` understand each other, what was found on the way, and what it costs.

| File of `crates/server/src` | What it ports | What it holds |
|---|---|---|
| `together/mod.rs` | `together.ts`, and `POST /api/together/save` of `app.ts` | The sessions: who may open one, the WebSocket at `GET /api/together`, what a connection may send and show, the save under the name of who saves, a version from outside joined to the text, and the timers, on the clock of the state |
| `together/text.rs` | What `together.ts` asks of `yjs` | The text of a session as a document of `yrs`: the seed of a revision, what a browser lacks, an update that is taken, and the text rewritten to another version |
| `together/awareness.rs` | `y-protocols/awareness` | The cursors: which state is newer, who is told, and a cursor that nobody renewed for 30 seconds |
| `together/wire.rs` | `lib0/encoding`, `lib0/decoding`, and the frames of `y-protocols/sync` | The numbers and the frames of the wire, read as `lib0` reads them |
| `together/json.rs` | `JSON.parse` and `JSON.stringify`, for what a cursor shows | A state read and written again as JavaScript does it, so that every browser is sent the bytes that the Node server sends |

The layer for agents, built on every module that a tool asks. [The layer for agents](#the-layer-for-agents) says why the protocol is written in the module, how it was shown that a client cannot tell the two servers apart, who reaches a tool, and what a request costs.

| File of `crates/server/src` | What it ports | What it holds |
|---|---|---|
| `mcp.rs` | `ALL /mcp` of `app.ts`, and `WebStandardStreamableHTTPServerTransport` of the SDK as `mcp.ts` sets it up | Who may ask, and the transport: the headers that a POST needs, the limit of a body, a batch, the answer as JSON, the stream of a GET, and each refusal with its status and its words |
| `mcp/protocol.rs` | `McpServer` and `Protocol` of the SDK | The messages of the protocol, the result of `initialize`, the errors of a method, and the order in which a batch is answered |
| `mcp/tools.rs` | The fifteen tools of `mcp.ts` | The list for a role, each tool over the view of the agent, what an error of the wiki becomes, and the call that is kept |
| `mcp/zod.rs` | What `mcp.ts` and the SDK ask of `zod` | One description of what a tool takes, which gives the JSON Schema of the list, the words of a refusal, and the arguments as the tool gets them |
| `mcp/json.rs` | `JSON.parse` and `JSON.stringify` | A body read as JavaScript reads it: the numbers, the order of the keys, a key written twice |
| `mcp/moment.rs` | `Date.parse` of V8 | The moment of `since` in `recent_changes` |

The addresses that join several modules. Each asks the modules above what they know and writes one answer. None reads a document around `view`: what a person may not read is left out by the same code as everywhere else.

| File of `crates/server/src` | What it ports | What it holds |
|---|---|---|
| `shell.rs` | `GET /api/me`, `GET /api/sign-in`, `GET /api/document` and `GET /api/upkeep` of `app.ts` | Who asks and what they may do, with the name, the logo and the menu of the wiki, the notices not read and what the installation offers. What the page of the sign-in needs before anyone signed in. A document with its page drawn, its links, who follows it, how often it was opened and what the person may do with it. And what the wiki asks to be looked after |

The four answers say nothing of writing together or of `/mcp`, as in `app.ts`, so they are the same with and without those two modules.

Every TypeScript file of `apps/server/src` has its Rust file, and every address of `app.ts` is answered. [The modules](#the-modules) lists them.

## Build, run and test

Rust 1.100.0, which `rust-toolchain.toml` names, and a PostgreSQL: the installation uses 18, and the tests run on 17. Docker for the tests, unless you have a PostgreSQL of your own for them.

```bash
pnpm install && pnpm bundles          # the scripts of the interpreter, in packages/engine/dist
cargo build --release                 # target/release/lonely-wiki
DATABASE_URL=postgres://wiki:password@localhost:5432/wiki cargo run -p lonely-wiki-server
```

`pnpm bundles` builds the three scripts that the interpreter runs. They are not in git, and `cargo` packs them into the program. Without them the build stops and says: "The scripts of the interpreter are not built (packages/engine/dist/hljs.js is missing). Run `pnpm install` and `pnpm bundles` at the root of the repository, then build again." `pnpm check`, `pnpm check:rust` and `pnpm compare` run it first. A build needs a C compiler, for the interpreter as for the cryptography.

The server reads the same variables as the Node one ([the table](../README.md#start-on-your-machine)), with three differences:

*   **`DATABASE_URL` is required.** PGlite is gone. A database that the Node server made opens with the Rust one, and the reverse: the migrations are the same statements with the same numbers.
*   **`WIKI_DATA` and the screens are found from the folder where the server is started.** The Node server finds the root of the repository from its own file. A compiled program has no such file, so `data` and `apps/web/dist` are looked for in the current folder. Start it at the root of the repository, or name the folders.
*   **`WIKI_WEB` is new.** It names the folder of the built screens, for a server that does not run from the repository.

### The flags

The flags are those of `main.ts`, and each does what it does there.

| Flag | What it does |
|---|---|
| `--sign-in` | Gives the owner a new address to sign in, and forgets the password, the second factor and the sessions that the owner had |
| `--new-owner-address` | Prints such an address and ends, without listening. It is looked at first: with it, no other flag is read |
| `--example` | Fills an empty wiki with the 15 documents of `examples/payments` and one proposal of an agent, keeps the built stories in `data/example/stories`, and starts no mirror even when `WIKI_MIRROR` is set |
| `--files-to-storage` | Moves the images and the files that the database holds to the bucket of `FILES_URL`, prints `Moved <n> versions of images and files to <the bucket>.` and ends. It ends with an error and a sentence when the installation names no bucket, when `FILES_URL` is not an address, and when the bucket refuses |

**The example needs a database of its own.** The Node server keeps the example in a PGlite inside `data/example/db` and does not read `DATABASE_URL` with `--example`. The Rust server has PostgreSQL only, so `--example` fills the database that `DATABASE_URL` names. Give it one that holds nothing else:

```bash
createdb -h localhost -U wiki wiki_example
DATABASE_URL=postgres://wiki:password@localhost:5432/wiki_example cargo run --release -p lonely-wiki-server -- --example
```

`fill` writes only into a wiki that has no document, so a second start leaves the example as people changed it. **Do not give `--example` the database of a real wiki**: a wiki with no document yet would be filled with the example, and `pnpm example` also passes `--sign-in`, which forgets the password, the second factor and the sessions of the owner. How `pnpm example` gets its database, a container or a database beside the real one, belongs to the cutover and is not built: `pnpm example` still starts the Node server.

### What the server says and how it ends

The server prints the lines that `main.ts` prints, in the same order: where the wiki is, the address for the owner to sign in when there is a new one, and one line for each thing that the installation does not have or names wrongly (the command line of lonely-chart, draw.io, the bucket, the email, the mirror). The token of the owner is printed once, on the standard output, and is written to no log and to no error. `tests/main.rs` starts the program and reads both outputs.

*   **It ends with 0** after `--new-owner-address`, after `--files-to-storage`, and when it is told to end.
*   **It ends with 1 and one sentence** without `DATABASE_URL`, with a database that it cannot reach (the sentence does not hold the password of the address), with a `PORT` that is not a port, and with a port that another program holds.
*   **SIGTERM and SIGINT** stop the listening at once. The requests that are being answered end, and the server ends after 2 seconds whatever is still open, as the Node server does. Measured in both with a connection that sent nothing, one that was kept alive, half of a head and half of a body: both end with 0, at once in the first two and after 2.0 seconds in the last two.

When the port is taken at the first start, the owner is made and the address to sign in is never printed, in both servers: the line comes after the port is held. `--sign-in` or `--new-owner-address` gives a new one.

The connection to PostgreSQL has no TLS yet. In `deploy/compose.yml` the database is on a private network beside the wiki, so nothing changes there. A database on another machine waits for it.

### The tests

```bash
pnpm check        # the TypeScript checks, then the Rust ones
pnpm check:rust   # only: cargo fmt, cargo clippy, cargo test, cargo deny
pnpm compare      # the same requests to both servers, and where the answers differ
```

The tests of the server need a PostgreSQL. `TEST_DATABASE_URL` names one that may create databases. Without it, `tools/test-db.sh` starts a container named `lonely-wiki-test-db` on `127.0.0.1:54330`, with its data in memory, and prints its address. `tools/test-db.sh --stop` removes it. To run one test file by hand:

```bash
TEST_DATABASE_URL="$(tools/test-db.sh)" cargo test -p lonely-wiki-server --test groups
```

Each test has a database of its own. The first test migrates a template database, named after the migrations, so a new migration makes a new template. Every test then asks PostgreSQL for a copy of it, which is much faster than migrating again, and drops the copy at the end.

The tests of the stories run a script for `/bin/sh` in the place of the command line of lonely-chart. Four of them need the real one. They find it as the TypeScript tests do, in `LONELY_CHART_BIN`, then in `data/bin/lonely-chart`, then in a checkout of lonely-chart beside this one, and without it they are skipped and say so. Two tests of the export open the archive with `unzip` and with Node, and are skipped on a machine that has neither. The tests of the email that leaves start a server of email inside the test, on `127.0.0.1` and without TLS, and read the message that arrives: no test asks another machine. The tests of the mirror need `git`. Each makes its folder in the folder of temporary files of the system and not under `target`, which is inside a checkout: a command of git that finds no repository where it runs looks for one above. They refuse to run when a variable such as `GIT_DIR` would send git to another repository.

Eight things keep the two servers the same while both exist:

*   **`fixtures/core/`** holds the cases that both languages must agree on. `crates/core/tests/fixtures.rs` and `packages/core/test/fixtures.test.ts` read the same files, so `packages/core` and `crates/core` cannot come apart without a test failing.
*   **`fixtures/server/`** holds the cases of the modules of the server that take a text and give a text: `merge`, `related`, `mentions`, `files` and `stories`, and those of `notices` and `mail`: `follows.json` (the folder of a path), `mail.json` (the subject and the text of 369 messages, in both languages) and `notices.json`. That last file is not made of calls. The TypeScript lives twelve short stories through the real `wiki.ts`, `comments.ts`, `notices.ts` and `mail.ts`, and the file keeps the rows that were written, what `notices` was told, every answer it gave and every message that went out. The Rust tests put the same rows in a database, tell the Rust the same, and compare each answer. `apps/server/test/fixtures.notices.ts` holds these cases. Two files more have a test of their own that writes them: `highlights.json` (the text of 486 pieces of HTML and of 1,605 pages, and 521 passages found or refused), by `fixtures.highlights.test.ts`, and `public.json` (50 values as text of HTML, 41 headers `Accept-Language`, 625 days in both languages, and a wiki that lived, with the rows it wrote and the bytes of 184 answers), by `fixtures.public.test.ts`, which sets the clock to UTC and uses `apps/web/index.html` as the page of the screens. The TypeScript writes them all: `apps/server/test/fixtures.test.ts` runs each function of `apps/server/src` on the inputs of `fixtures.cases.ts`, a few written by hand and most made by chance from a seed, and keeps what it answers. The same test then fails when the TypeScript answers something else, and the tests of `crates/server` fail when the Rust does. `TZ=UTC UPDATE_FIXTURES=1 pnpm vitest run apps/server/test/fixtures.test.ts` writes them again. The texts of `guides` are not cases: `node tools/guides.mjs` writes `crates/server/src/guides/texts.rs` from `guides.ts`, and the same TypeScript test fails when the file is not what the script would write.
*   **`crates/server/tests/migrations.rs`** reads `apps/server/src/db.ts` and fails when the list of migrations in Rust is not the same statements in the same order.
*   **`crates/server/tests/node/`** holds what the Node code itself answers, for the modules whose other side is another server: the signatures of `aws4fetch`, what `jose` says of 164 tokens, the passages and the vectors of the search by meaning, the papers of Crossref. `node crates/server/tests/node/fixtures.mjs` writes the files again, from the TypeScript of `apps/server/src`, with a `fetch` that asks no network. The Rust tests read them and expect the same. `example.json` has a script of its own, `node crates/server/tests/node/example.mjs`: the edits of `exampleEdits()`, the rows of a wiki after `fill()`, and the commits that `mirror.ts` writes for that wiki and for three changes after it, with the clock of the revisions fixed. `mcp.json` has a script of its own too, `node crates/server/tests/node/mcp.mjs`: what the Node server answers at `/mcp` ([the layer for agents](#the-layer-for-agents)).
*   **`fixtures/markdown/`** holds what the Node server answers for 6,605 pages, and for the libraries that read an address in a text. `apps/server/test/pages-fixtures.test.ts` reads the pages in TypeScript, and `crates/server/tests/markdown.rs` and the tests beside `markdown/linkify.rs`, `mdurl.rs`, `punycode.rs` and `unicode.rs` ask the Rust server the same. [The pages](#the-pages) says what is in them.
*   **`fixtures/engine/`** holds what highlight.js, KaTeX and Mermaid answer in Node for 6,985 inputs. `tests/engine.rs` and `tests/mermaid.rs` ask the interpreter the same.
*   **`pnpm compare`** starts both servers, each on a new database, sends them the requests of `tools/compare/requests/`, and prints every answer that differs: the status, the body, the headers that matter and the cookies. It is not part of `pnpm check`. `LONELY_CHART_BIN=... pnpm compare story` gives both servers the command line of lonely-chart, so that each builds the stories of that file. Without it both keep a story unchecked.
*   **`node tools/compare/mirror.mjs`** is the same idea for the mirror, which has no address to ask. It starts both servers with a mirror folder each, fixes the clock of the table `revisions` in both databases, since the date of a commit is the moment of a revision, and sends both the same changes: a folder that starts late, moves, a swap, a deletion, a restore, an image, a file, paths outside ASCII and paths that start with a dash, a proposal that a person approves, a push, a push that fails, and three things that stop the mirror. A program named `git`, first in the `PATH` of both servers, writes down each command with its arguments, its input and who it says the author is. The script prints where the commits, the files, the commands or the log differ, and ends with an error when they do. It is not part of `pnpm compare`.

Writing together has a command of its own beside `pnpm compare`, since a session is a WebSocket that both ends write to:

```bash
node tools/compare/together.mjs           # the session of the browser's own module, then the probes, against both servers
node tools/compare/together.mjs --slow    # adds the cursor that nobody renews for 30 seconds
```

It fails when the two servers differ in something that its list of known differences does not name ([Writing together](#writing-together)).

## The crates

Only permissive licenses. `cargo deny check licenses` runs in `pnpm check` with `deny.toml`, which allows MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, Zlib, Unicode-3.0 and CDLA-Permissive-2.0, and nothing with a copyleft. No crate under MPL-2.0 is in the tree.

| Crate | License | Used by | Why |
|---|---|---|---|
| `axum` 0.8 | MIT | server | The addresses and the middleware, on `tokio` and `hyper`. Without its default features: only HTTP/1, the query and the `tokio` listener |
| `tokio` 1 | MIT | server | The runtime: the network, the timers, the signals, and the threads where a fingerprint is computed. With its `process` and `io-util` features in the server, for the command line of lonely-chart |
| `tokio-postgres` 0.7 | MIT or Apache-2.0 | server | The client of PostgreSQL. A statement is the same text with `$1` as in `pg` of Node, so the SQL of the TypeScript is copied and not rewritten |
| `deadpool-postgres` 0.15 | MIT or Apache-2.0 | server | The pool, with a cache of prepared statements for each connection |
| `serde` 1, `serde_json` 1 | MIT or Apache-2.0 | core, server | JSON in and out. `serde_json` keeps the order of the keys, as JavaScript does |
| `scrypt` 0.12 | MIT or Apache-2.0 | server | The fingerprint of a password, in the format of the Node server, so the passwords that exist still match |
| `sha2` 0.11 | MIT or Apache-2.0 | server | SHA-256 of a token: only the fingerprint of a token is kept |
| `sha1` 0.11, `hmac` 0.13 | MIT or Apache-2.0 | server | The codes of the second factor, which RFC 6238 computes with HMAC-SHA-1 |
| `subtle` 2 | BSD-3-Clause | server | Compares two fingerprints in the same time whatever they hold |
| `getrandom` 0.4 | MIT or Apache-2.0 | server | The random bytes of a token, a salt and a key, from the operating system |
| `base64` 0.23 | MIT or Apache-2.0 | server | The token of the address that signs in, and the fingerprint of a password |
| `qrcode` 0.15 | MIT or Apache-2.0 | server | The QR code of the second factor, as rows of modules. Without its default features, so no image crate enters |
| `url` 2 | MIT or Apache-2.0 | server | Reads `Origin`, `WIKI_URL` and `DRAWIO_URL` as a browser does |
| `unicode-normalization` 0.1 | MIT or Apache-2.0, and Unicode-3.0 | core, server | NFKC of a password and NFC of a path, as `String.prototype.normalize` |
| `fancy-regex` 0.22 | MIT | core | The patterns of `packages/core` that look ahead or back, which the `regex` crate does not do |
| `saphyr-parser` 0.4 | MIT or Apache-2.0 | core | The events of YAML, for the front matter of a page |
| `flate2` 1 | MIT or Apache-2.0 | core, server | Inflates the compressed diagram of a draw.io file, and deflates the files of the export, with its backend in Rust. It also gives the checksum of each file of the zip. It packs the scripts of the interpreter at the build and unpacks one when its library is first used: 3.10 MB of scripts are 1.04 MB in the program |
| `hyper-util` 0.1, `http-body-util` 0.1 | MIT | server | The client of HTTP for the requests to other servers, on the `hyper` that `axum` already brings. Only HTTP/1.1, no proxy, no compression |
| `hyper-rustls` 0.27, `rustls` 0.23 | Apache-2.0 or ISC or MIT | server | TLS for those requests, in Rust: no OpenSSL of the system is linked. The key exchange that resists a quantum computer is preferred, as Node does |
| `aws-lc-rs` 1 | ISC and (Apache-2.0 or ISC). Its `aws-lc-sys` adds MIT and BSD-3-Clause | server | The cryptography of `rustls`, and the check of the signature of a token of the identity provider. It compiles C: the build needs a C compiler |
| `webpki-roots` 1 | CDLA-Permissive-2.0 | server | The certificates that Mozilla trusts, compiled in, so the server does not depend on the files of the machine |
| `lettre` 0.11 | MIT | server | Speaks SMTP to the server of email, over the `rustls` and the `aws-lc-rs` of the rows above. Only its features `smtp-transport`, `tokio1-rustls`, `aws-lc-rs`, `webpki-roots` and `hostname`: no writer of messages, no file or `sendmail` transport, no pool, no native TLS |
| `rquickjs` 0.15.0 | MIT; it carries QuickJS-NG, MIT | server | The interpreter of JavaScript of `engine/`. It gave the same bytes as Node for the three libraries, stops a call at a limit of time or memory, and goes on afterward ([decision 13](decisions/0013-three-libraries-run-in-an-interpreter-inside-the-server.md)) |
| `entities` 1.0.1 | MIT | server | The table of the names of HTML entities, `&amp;` and 2,124 more, for the Markdown |
| `nix` 0.32 | MIT | server, on Unix | SIGTERM for a command of git that takes too long, as Node sends it: git then removes its lock, where one that is killed leaves `index.lock` and every command after it fails. The standard library and `tokio` only kill. Only its `signal` feature. It brings `cfg_aliases` (MIT) |
| `futures-util` 0.3 | MIT or Apache-2.0 | server | `join_all`, to check the edits of a change and build its stories side by side, as `Promise.all` does in `wiki.ts`. Only its `alloc` feature. It was in the tree already, under `hyper-util` |
| `yrs` 0.28 | MIT | server | The text of a session of writing together: the port of Yjs in Rust, which reads and writes the updates of the `yjs` of the browser. Only its feature `sync`, which lets a document be held by the threads of `tokio`. Not its `yrs::sync` module for the cursors, which does not follow `y-protocols` ([Writing together](#writing-together)) |
| `axum` with `ws`, which brings `tokio-tungstenite` 0.29 and `tungstenite` 0.29 | MIT, and MIT or Apache-2.0 | server | The WebSocket of a session. `tungstenite` is named by the server to read why a message was refused, so that a message that is too long closes with 1009 as `ws` does. Without TLS and without compression |
| `hyper` 1 | MIT | server | Already in the tree under `axum`. Named to write the words of a refusal, `HTTP/1.1 403 Refused`, as the Node server does |
| `tower` 0.5, `http-body-util` 0.1 | MIT | the tests of the server | Call the application without a socket, and read a body |
| `tokio-tungstenite` 0.29 | MIT | the tests of the server | The browser of the tests of writing together: a WebSocket over a real connection. `futures-util` gets its `sink` feature for it |

The scripts of the interpreter are built from npm packages that the screens and the Node server already use, so `pnpm-lock.yaml` resolves nothing new. `packages/engine` pins them, and its build refuses a package whose license `deny.toml` does not allow:

| Package | License | What the interpreter does with it |
|---|---|---|
| `highlight.js` 11.13.0 | BSD-3-Clause | Colors a block of code: `highlight.js/lib/common`, as `markdown.ts` |
| `katex` 0.19.1 | MIT | Draws a formula |
| `@vscode/markdown-it-katex` 1.1.2 | MIT | Its two renderers write the HTML around a formula, and the formula in the color of an error |
| `mermaid` 13.0.0 | MIT | Reads a diagram. It brings 37 packages into its script |
| `rolldown` 1.5.0 | MIT | Builds each script. It is the bundler that the screens are built with, and is not in a script |

The notices of the licenses of the 41 packages inside the scripts are at the top of each script, so inside the program, and in `packages/engine/dist/NOTICES.txt`.

A later stage adds `yrs` for writing together, with the module that needs it. It is not a dependency today.

Nine choices have a reason that is not in the table:

*   **`tokio-postgres` with `deadpool`, and not `sqlx`.** The Node server writes plain SQL with `$1` and reads rows by name. `tokio-postgres` does exactly that, with a small tree of dependencies and no macro. `sqlx` without its macros gives no check that this one lacks, and brings more. The cost: the Rust type of a parameter must be the one PostgreSQL expects (see [SQL](#sql)).
*   **Markdown is a port by hand, and no crate.** The HTML of a page has to be the bytes that markdown-it 15.1.0 writes, with addresses found as linkify-it finds them, the notes of `markdown-it-footnote`, the formulas found as `@vscode/markdown-it-katex` finds them, and the rules of the wiki between them. Four crates were given 1,154 texts, the 652 examples of the CommonMark specification among them, and compared with markdown-it with raw HTML off:

    | Crate | License | Same HTML, addresses not looked for | Same HTML, as `markdown.ts` sets it up |
    |---|---|---|---|
    | `markdown-it` 0.6.1 | MIT | 1,129 | 1,096 |
    | `comrak` 1.4.0 | BSD-2-Clause | 929 | 897 |
    | `markdown` 1.0.0 | MIT | 860 | 875 |
    | `pulldown-cmark` 0.13.6 | MIT | 842 | 799 |

    The closest, `markdown-it`, is a port of the same library, last released in July 2024. It finds addresses with another algorithm, draws tables and empty quotes differently, and its footnotes agreed on 8 texts of 26. Closing those differences means changing its insides in a fork, with every rule of the wiki written against its tokens. The port by hand is the JavaScript line for line, which is what the tests then prove: it gives the same HTML for all 1,154 texts. `ammonia` is not needed: no HTML that a page writes reaches the reader, since every `<` of a page is written as `&lt;`.
*   **XML and YAML.** `xml.rs` is a port by hand of the reader that the Node server uses, because the problems of a diagram quote its messages. For YAML the events come from `saphyr-parser` and `yaml.rs` builds the values by the rules of the Node library. The message of a YAML error is not the same text in both, so the fixtures compare its start only.
*   **The comparison of lines, by hand.** Whether two edits of a page meet depends on which lines each is said to replace, and two programs that both find a shortest difference do not always find the same one. `merge.rs` holds the search of `diff` 9.0.0 written again, about 150 lines, with the same choice where two paths are as long. It was measured on 2026-12-24: for the 2,026 comparisons of `fixtures/server/merge.json`, the port gives what the package gives every time, and `similar` 3.3.0 (Apache-2.0) gives it 1,726 times with its Myers, 1,727 with its patience and 1,873 with its LCS. With 30,000 generated merges in the place of the 1,000 that are kept, the port agrees on all of them and on their 60,026 comparisons.
*   **The zip, by hand.** A zip without encryption, without parts and without the 64-bit fields is a header before each file, a directory and an end: about 100 lines over `flate2`, which the tree has already. The `zip` crate 9.10.1 (MIT) also reads archives and brings features and dependencies that the export does not use. The archive is checked against what `fflate` writes, entry by entry, and is opened by `unzip -t` and by the reader of `fflate`.
*   **`hyper-util` with `hyper-rustls`, and not `reqwest`.** The five modules ask for little: a GET, a POST or a PUT with a few headers, a time limit, a limit on what is read of the answer, and one of three behaviors when the answer sends the wiki elsewhere. No cookie, no proxy, no compression, no HTTP/2. `hyper` and `tokio` are in the tree already, so the smaller client adds 13 crates to the 151 of the server. `reqwest` was not added to the server to count them: in the program below it brings 41 crates more than the smaller client. Measured on 2026-12-24 with a program that only makes one request over TLS (macOS arm64, release, stripped), against the same program with `tokio` alone at 581,936 bytes and 2.49 MB of memory:

    | Client | TLS provider | Bytes | Memory after one request | Crates |
    |---|---|---|---|---|
    | `hyper-util`, `hyper-rustls` | `ring` | 2,140,400 | 3.23 MB | 44 |
    | `hyper-util`, `hyper-rustls` | `aws-lc-rs` | 3,582,448 | 3.34 MB | 43 |
    | `reqwest` 0.13 | `ring` | 2,739,664 | 8.09 MB | 85 |
    | `reqwest` 0.13 | `aws-lc-rs` | 4,165,104 | 8.21 MB | 84 |

    What `reqwest` gives and the wiki now writes itself is in `fetch.rs`: following a redirect as `fetch` does, the time limit, and the limit of an answer.
*   **`aws-lc-rs`, and not `ring`.** `rustls` 0.23.48 marks its `ring` provider as deprecated, because `ring` has no key exchange that resists a quantum computer. Node 26 agrees on `X25519MLKEM768` with a server that has it, so a Rust server on `ring` would ask the same servers with a weaker handshake than the Node server does. `aws-lc-rs` also verifies the signatures that `jose` verifies and `ring` does not: `ES512` and the three `ML-DSA`. The cost is 1.4 MB of binary in the program above. `cargo deny check licenses` passes with the `deny.toml` that existed.
*   **The token of the identity provider is verified by the wiki's own code, and not by `jsonwebtoken`.** `jsonwebtoken` 12 does not verify `ES512`, the name `Ed25519` or `ML-DSA`, which `jose` does, and its rules for the claims, for the choice of a key in a set and for a header are not those of `jose`: a token that one believes the other refuses. Its feature for cryptography in Rust adds about 47 crates. The rules of `jose` that `oidc.ts` relies on are some 250 lines, written out in `oidc.rs` over the signature checks of `aws-lc-rs`, and held to `jose` by the 164 tokens of `tests/node/oidc.json`.
*   **The Model Context Protocol is written by the wiki's own code, and not by `rmcp`.** `rmcp` is the SDK of the protocol in Rust, under Apache-2.0. It cannot give the answers of the Node server byte for byte, and it adds 45 packages. [The layer for agents](#written-in-the-module-and-not-with-rmcp) has the comparison. No crate entered for `mcp`.
*   **`lettre` for the conversation with the server of email, and the message written by hand.** `lettre` is the SMTP client that most Rust programs use, under MIT, and it runs on `tokio` and on the `rustls` that the tree has. Its feature `builder`, which writes a message, needs `quoted_printable`, whose license is 0BSD. That license is permissive and `deny.toml` does not allow it, so the feature stays off and `mail.rs` writes the message: eight headers in the order of `nodemailer`, a subject and a name outside ASCII as the encoded words of RFC 2047, and the text as 7bit when it is ASCII in short lines, as base64 when more than a third of it is outside ASCII, and as quoted-printable otherwise. It is under 200 lines, and a message is always ASCII, so every server takes it. `mail.rs` also uses the connection of `lettre` and not its transport. The transport signs in whenever it has a user, and `nodemailer` signs in only when the server says that it takes a sign-in. And each step is named in the reason of a failure, with the password taken out, which needs the steps one by one. Measured on 2026-12-24 (macOS arm64, release, stripped): the server grows from 7,838,816 to 8,343,488 bytes, 0.5 MB, with `notices`, `mail` and the 5 crates that `lettre` adds to the 164 of the server (`lettre`, `email_address`, `nom`, `hostname`, `futures-io`). Before the modules that speak to other servers were in the tree, the same change took the server from 4,438,704 to 7,394,736 bytes with `aws-lc-rs` and to 5,985,312 with `ring`: nearly all of the growth is TLS, which the server now has for another reason.

## The pages

`markdown/` reads the Markdown of a page in Rust, and `engine/` runs the three JavaScript libraries that have no equal in Rust.

```mermaid
flowchart LR
  text[Text of a page] --> parse[markdown/: the tokens of the page, in Rust]
  parse -->|each block of code with a language| hljs[engine/: highlight.js]
  parse -->|each formula| katex[engine/: KaTeX]
  hljs --> render[markdown/: the HTML, in Rust]
  katex --> render
  parse --> render
  diagram[Text of a diagram] --> mermaid[mermaid.rs] --> check[engine/: Mermaid]
```

| File of `crates/server/src/markdown` | What it ports |
|---|---|
| `mod.rs` | `markdown.ts`: `render_page`, `words_of`, `mermaid_of`, `slug`, `page_url` |
| `chain.rs`, `block.rs`, `inline.rs`, `render.rs`, `token.rs`, `common.rs` | markdown-it 15.1.0 as `markdown.ts` sets it up, the notes of `markdown-it-footnote` 4.1.0, how `@vscode/markdown-it-katex` 1.1.2 finds a formula, and the rules of the wiki: tasks, `[[links]]`, blocks named `mermaid`, links to other sites |
| `linkify.rs`, `mdurl.rs`, `punycode.rs`, `unicode.rs` | linkify-it 6.1.2, mdurl 2.1.0, punycode.js 2.3.1 and the classes of characters of uc.micro 3.0.0 |

*   **`render_page` waits for the interpreter without holding a thread of the server.** It reads the text, asks the interpreter for the colors of each block of code and the drawing of each formula, and then writes the HTML. Reading and writing are plain Rust and take the time in the tables below.
*   **Each library has an interpreter of its own, on a thread of its own,** made the first time the library is asked for and kept. A wiki without a diagram never loads Mermaid.
*   **The interpreter is a `Part` of the state:** `state.part::<Engine>()`. One line of `lib.rs` declares the module, since it belongs to no TypeScript file. A `Wiki` that was made without a server, as a test makes one, asks `Engine::shared()`, one engine for the whole program, as the libraries of the Node server are loaded once for the whole program.
*   **Two things ask it today:** `POST /api/preview` draws a text that is being written, with the links that whoever asks may follow, and `Wiki::mermaid_problems` checks a `.mmd` document and each diagram of a page before a change is saved.
*   **Raw HTML is shown as text.** `tests/markdown.rs` reads the HTML of 1,500 pages and more, the hostile ones among them, and fails on a tag or an attribute that the Markdown does not write, on an attribute of an event, and on an address that a browser would run.

### The limits of the interpreter

The Node server had none of these. Each is far from what a page needs: the largest inputs that were measured take at most a tenth of the time and a third of the memory.

| Library | One call may take | The interpreter may hold | Answers kept | What a person sees past a limit |
|---|---|---|---|---|
| highlight.js | 3 s | 96 MiB | 8 MiB | The block of code without colors |
| KaTeX | 2 s | 64 MiB | 4 MiB | The formula in the color of an error, as KaTeX shows a wrong formula, with "This formula is too large to draw." |
| Mermaid | 3 s | 128 MiB | 1 MiB | The check answers "This diagram is too large to check. Divide it into smaller diagrams." |

*   **The stack of each interpreter is 16 MiB,** which decides how deep a formula may nest.
*   **A call that is stopped does not end the interpreter.** It goes on with the next call, and is made again only when more than half of its memory is still held.
*   **An answer made at a limit is kept for a minute,** and one line is written to the log. Every other answer is kept until the room of its library is needed, the one asked longest ago first.
*   **Loading a library has no limit of time,** and the line of those who wait for an interpreter has no limit of length.

### The proof

The tools in `tools/fixtures/` ask the Node server and write its answers; the tests ask the Rust server the same and compare every byte. A long answer of a generated family is kept as its SHA-256 and its length.

```bash
node tools/fixtures/markdown.mjs          # fixtures/markdown/pages-*.json and names.json
node tools/fixtures/links.mjs             # fixtures/markdown/links-*.json
node tools/fixtures/engine.mjs            # fixtures/engine/*.json
node tools/fixtures/markdown.mjs --full   # every answer whole, to see where two answers differ
```

| Family of `fixtures/markdown` | Pages | What is in it |
|---|---|---|
| `commonmark` | 440 | Every construct of CommonMark, section by section. The cases are written for this project in `tools/fixtures/pages/`: the examples of the specification are under a share-alike license and are not copied |
| `emphasis` | 421 | Runs of `*`, `_` and `~` beside every kind of neighbor |
| `entities` | 34 | Every name of an entity, 2,125 of them, and the numbers at every edge |
| `tables`, `strikethrough`, `tasks` | 45, 21, 20 | |
| `linkify` | 45 | Addresses written in the text, and links to other sites |
| `footnotes` | 96 | Notes, each page with and without a name for its text |
| `wikilinks` | 90 | Every shape of `[[link]]` and `![[embed]]`, each kind of document, each page for the screens and for a reader without scripts |
| `formulas` | 52 | Every position where `$` opens a formula or does not |
| `code` | 132 | Every language of `highlight.js/lib/common` by each of its names, and unknown ones |
| `mermaid` | 36 | Blocks named `mermaid`, for the screens and without scripts |
| `headings` | 26 | Accents, repeats, scripts without capitals, and the first words of a page |
| `hostile` | 76 | Scripts, attributes of events and addresses that run, in every place of a page |
| `odd` | 37 | Line breaks of Windows, the character zero, lengths at each limit, nesting a hundred and fifty deep |
| `files` | 34 | Every Markdown file under `docs/`, `examples/` and `agent-kit/` |
| `shuffled`, `mixed`, `soup` | 500, 2,000, 2,500 | Made by a generator with a fixed seed: lines of those files in another order, blocks put together, and marks in any order |

The families `files` and `shuffled` hold the files as they were when the tool last ran, and the tests read the copy in the fixture, so a change of `docs/` breaks no test, and the next run of the tool rewrites those two families.

For each page six answers are compared: the HTML, the headings, the diagrams, and the first words three ways. **All 6,605 pages agree on all six.** So do the 69 anchors and addresses of `names.json`, the 13,035 cases of the libraries that read an address, and the 6,985 answers of the interpreter, with the differences that [the last section](#where-the-two-servers-differ-today) lists.

Three longer comparisons were made and are not kept:

*   **510,000 generated pages,** in five runs with other seeds. The first run found two pages that differed, both by one rule of the notes; it was corrected, and all agreed afterward.
*   **The 652 examples of the CommonMark specification** and 502 other texts of the tests of `pulldown-cmark`, read from the copy that `cargo` keeps on the machine. All agree.
*   **360,000 texts given to the libraries that read an address.** All agree.

```bash
node tools/fixtures/markdown.mjs --soak 1000 60000 /tmp/more.json
MARKDOWN_MORE=/tmp/more.json cargo test --release -p lonely-wiki-server --test markdown more
```

The tests were also run on Linux, on arm64 with Debian 12 in a container: `tests/markdown.rs`, `tests/engine.rs` and `tests/mermaid.rs` pass. Linux on x86-64, which the check of GitHub uses, was not run before the merge.

### What it costs

Measured on 2026-12-24 on an Apple M3 Max, with release builds and Node 26.13.1. "Again" is the median of 30 more draws of the same page, with the answers of the interpreter kept.

| Page | Rust, first draw | Rust, again | Node, first draw | Node, again |
|---|---|---|---|---|
| The eight pages of `examples/`, 154 to 1,019 bytes | 0.007 to 1.2 ms, and 29 ms and 13 ms for the two that load a library | 0.004 to 0.025 ms | 0.08 to 3.7 ms | 0.03 to 0.30 ms |
| `docs/server-in-rust.md`, 28 kB | 1.7 ms | 0.52 ms | 1.8 ms | 1.13 ms |
| `docs/architecture.md`, 62 kB | 2.2 ms | 0.65 ms | 13.6 ms | 1.54 ms |
| A page of 128 kB and 4,250 lines, no code and no formula | 9 ms | 7.5 ms | 44 ms | 18.5 ms |
| A page with 100 blocks of code and 300 formulas, 32 kB | 240 ms with the two libraries to load, 155 ms with them loaded | 0.43 ms | 63 ms | 17 ms |

*   **Node pays 91 ms before its first page,** to load `markdown.ts` and its libraries. The Rust server pays for a library when a page first needs it: 14 ms for highlight.js, 24 ms for KaTeX, 175 ms for Mermaid.
*   **A new block of code costs about 0.15 ms and a new formula 0.25 ms** in the interpreter. That is the last row: with the libraries loaded and no answer kept it takes 155 ms where Node, once warm, takes 17 ms, nine times slower. With the answers kept it takes 0.43 ms, forty times faster.
*   **Thirty-one hostile pages,** such as 50,000 `[` or 5,000 addresses, took from 0.1 to 31 ms, and none took longer than in Node.

Resident memory of a program that draws pages, after each step:

| Step | Linux arm64, in a container | macOS |
|---|---|---|
| Before any page | 3.8 MB | 7.7 MB |
| The pages of `examples/` without code or formulas, 50 times | 5.8 MB | 10.4 MB |
| The ones with code or formulas, 50 times | 13.4 MB | 19.3 MB |
| The first check of a diagram | 43.9 MB | 62 MB |
| The page of 128 kB, 100 times | 65 MB | 340 MB |

The last row is the reading of a long page, not the interpreter: its tokens take about 10 MB while it is drawn. Linux gives that memory back. The allocator of macOS kept 260 MB of it after a hundred draws, and no more after six hundred.

The program `lonely-wiki` itself, built for release and asked at its addresses on macOS, held 9.9 MB when it started, 13.1 MB after the pages of `examples/` without code or formulas were drawn 50 times at `POST /api/preview`, 22.5 MB after the ones with code or formulas, and 65.1 MB after the first diagram was checked at `POST /api/check`, which took 181 ms; a second diagram took 4.5 ms. `docs/architecture.md` drawn 100 times at the address took 2.7 ms each, with the search for its links in the database, and left 66.7 MB. A page of 134 kB drawn 100 times left 80.6 MB.

The program `lonely-wiki` built for release is 9,117,952 bytes without the pages, with `Wiki::mermaid_problems` empty and no `POST /api/preview`, and 11,702,352 bytes with them: 2.58 MB more, of which 1.04 MB are the three scripts.

### What the cutover adds to the Dockerfile

The `Dockerfile` builds the Node server today and is not changed. When the Rust server takes its place:

*   A stage with Node runs `pnpm install --frozen-lockfile` and `pnpm bundles`. It needs `deny.toml`, which the build of the scripts reads for the licenses that are allowed.
*   The stage that runs `cargo build --release` copies `packages/engine/dist` first, and needs a C compiler.
*   The image carries `packages/engine/dist/NOTICES.txt` beside the program.

## How a module is ported

**The TypeScript is the specification.** A port gives the same answer: the same status, the same JSON with the keys in the same order, the same words in an error. What looks wrong in the TypeScript is ported as it is and reported, not corrected here.

**A port edits its own file.** For a module `name`: `crates/server/src/name.rs` (or a folder `name/` when it is large), its tests in `crates/server/tests/`, a file in `tools/compare/requests/`, the dependencies in the two `Cargo.toml`, its rows in this page. It does not edit `lib.rs`, `app.rs`, `state.rs`, `events.rs` or the file of another module. That is what lets several modules be written at the same time. When a port needs something of the foundation that is missing, it says so in its report, and the change is made apart.

### Names

A file has the name of the TypeScript file, with `_` for `-`. A function has the name of the TypeScript one in snake case: `signInWithPassword` is `sign_in_with_password`. A comment says the rule and its reason in plain words, as the TypeScript does. Every public item has a doc comment (`missing_docs` is an error), and `unsafe` is forbidden.

### Errors

`errors::Result<T>` everywhere. `Error::wiki(status, message)` is `new WikiError(status, message)`: the answer is `{"error": message}` with that status, and `with_details` adds `details`. Anything else, such as an error of the database, becomes `Error::Internal` with `?`: it is written to the log and answered as 500 with `The wiki failed to answer. The error is in its log.`, so nothing of the inside leaves. No `unwrap`, `todo!` or `unimplemented!` outside the tests: clippy refuses them.

### State and parts

A handler takes `State(state): State<AppState>`. The state has `config()`, `db()` and `principals()`. A module that keeps something for as long as the server runs, such as a cache, a clock or a sender of email, makes it a `Part` in its own file and reads it with `state.part::<Mine>()`. The part is made the first time someone asks. A test puts its own with `state.put(...)`. So no module adds a field to `state.rs`.

### Addresses

`routes()` of a module returns its addresses, written as `app.ts` writes them, with `{id}` for `:id`. It is merged into the application already. The comment at the top of each file lists the addresses that the module owns. An address that needs several modules belongs to `shell.rs`.

```rust
async fn set_visitors(State(state): State<AppState>, User(user): User, input: Input) -> Result<Response> {
    require_role(&user, Role::Owner)?;
    let On { on } = input.read(&object([("on", boolean())]))?;
    state.principals().set_public(on).await?;
    Ok(reply::json(&json!({})))
}
```

*   **Who asks.** Everything under `/api`, `/render` and `/raw` asks for a sign-in before the handler runs, except the addresses in `auth::OPEN`. `User(user)` is who asks, a visitor included. `require_role` and `at_least` are those of `principals.ts`, and `auth::person` refuses a visitor and an agent.
*   **The body.** `Input` holds the bytes. `input.read(&schema)` checks them when the handler asks, so the role is refused before the body, as in the TypeScript. A schema is built with `object`, `string`, `int`, `boolean`, `one_of`, `array`, `union` and `.max()`, `.min()`, `.optional()`, `.nullable()`, `.default()`, and says what `zod` 4 says when the body is wrong. `read_or_empty` is for the address that takes no body or any.
*   **A number in the address.** `auth::number` reads it as `Number()` of JavaScript does and refuses what is not a whole number.
*   **A value of the question of the address.** `auth::query(raw, "path")` reads it as `c.req.query("path")` of Hono does: the first value that has the name, a `+` as a space, and an escape that is not one left as it is written. The handler takes `RawQuery(raw)`. Every module calls this one function.
*   **The answer.** `reply::json`, `reply::text` and `reply::html`. JSON is written as `JSON.stringify` writes it, so `1.0` is `1`.

### SQL

The statements are copied from the TypeScript. `Db` and a transaction both have `query`, `first`, `one`, `execute` and `json`, from the trait `Queries`, so a function that takes `&impl Queries` runs inside a transaction or outside one.

*   **A transaction** is `let tx = db.begin().await?;`, the statements on `tx`, then `tx.commit().await?`. A transaction that is dropped without a commit is rolled back, so `?` in the middle is safe.
*   **The type of a parameter** is the one PostgreSQL expects: `i32` for `int`, `&[i32]` for `int[]`, `&str` for `text`, `db::Moment` for `timestamptz`, `db::Day` for `date`. A wrong type is an error when the statement runs, not when it compiles, so every statement needs a test that runs it. A number of a body is an `i64`: `db::int` and `db::ints` make it an `i32`, or the error that PostgreSQL gives the Node server.
*   **A row as JSON.** `json` and `row_to_json` give a row as `pg` of Node gives it: an `int` as a number, a `bigint` as text, a `timestamptz` as the ISO text with milliseconds. Use them where the TypeScript sends rows as they come.
*   **A migration** is added to `db.ts` and to `migrations.rs`, the same statement in both. A published one is never edited.

### What one module tells the others

When a change is published, proposed or decided, `wiki` calls `events::changed`. A new comment calls `events::commented`. These call the functions that `notices`, `mail`, `webhooks`, `together`, `mirror`, `meaning`, `stories`, `store` and `public` have in their files already, empty, with the signature they keep. A module is ported by filling its function, and whoever calls the event does not change.

### Another server

A module that asks another server builds a `fetch::Request` and gives it to the sender of `fetch::of(&state)`. The request says how long it waits, how much of the answer it keeps (`Keep::AtMost(bytes)`, and an answer that is larger fails), and what a redirect does: `Redirect::Follow` as `fetch` of Node, `Redirect::Refuse` for `redirect: "error"`, `Redirect::Leave` for `redirect: "manual"`. Every limit and every refusal of the TypeScript is kept, and the size of an answer is limited where the TypeScript reads without a limit. A test gives the module a sender of its own with `fetch::sender_of`, or starts a listener on this machine: no test asks another machine. `fetch::number`, `fetch::string` and `fetch::base64` read a value of an answer as `Number()`, `String()` and `Buffer.from(text, "base64")` of JavaScript do.

### Time and chance

What depends on the time takes a `passwords::Clock`, so a test moves it. `Principals::with_clock` shows how. Random bytes come from `getrandom`.

### Tests

The tests of a module are the tests of its TypeScript test file, one for one, with the name of the test as the name of the function. They are in `crates/server/tests/<name>.rs` and start with `mod kit;`.

*   `Kit::new().await` gives a new database, the application and a clock. `Kit::with(|config| ...)` changes the configuration first.
*   `kit.ask(method, path, cookie, body)`, `kit.bearer(token, path, body)` and `kit.send(...)` call the application without a socket and give an `Answer` with `status`, `json()`, `error()`, `header()` and the cookies.
*   `kit.create(name, kind, role, email)` gives access, `kit.enter(body)` signs in, `kit.later(milliseconds)` moves the clock.
*   `kit.state` is the state of the server, `kit.db()` its database and `kit.now` its clock. A test gives a module its own part with `kit.state.put(...)`, and a clock that reads `kit.now`.
*   A helper that the tests of one module need goes in that test file. `kit/mod.rs` changes only for what every module needs.
*   A test file may start with `#![allow(clippy::unwrap_used, reason = "...")]`: a helper of a test fails the test.
*   A test that needs a module that is not built is left out and listed in [the tests that wait](#the-tests-that-wait). Whoever ports that module adds it. Every module is built now, and the list is empty.
*   A function that takes a text and gives a text is run in Node on many inputs, and what it answers is kept in `fixtures/server/<name>.json` for both tests to read: add the call and its inputs to `apps/server/test/fixtures.test.ts` and `fixtures.cases.ts`. A test file that asks no database does not say `mod kit;`. A module that keeps rows and is told by `wiki` has its cases made the other way, as `notices.json` is: the TypeScript lives a story and the file keeps the rows and the answers.

Then add `tools/compare/requests/<name>.mjs`, with requests to the addresses of the module, and run `pnpm compare <name>`. It shows what no test thought of: a header, the order of two keys, the words of an error for a body that nobody tried.

## The modules

One row for each TypeScript file of `apps/server/src`. The modules of one group need nothing of each other, so different people or agents port them at the same time. A group starts when the groups before it are merged.

**Built**

| TypeScript | Rust | Tests |
|---|---|---|
| `config.ts`, `errors.ts`, `db.ts` | `config.rs`, `errors.rs`, `db.rs`, `migrations.rs` | Beside the code, and `tests/migrations.rs` |
| `passwords.ts` | `passwords.rs` | Beside the code: the two tests of `accounts.test.ts`, and fingerprints made by the Node server |
| `second-factor.ts` | `second_factor.rs` | Beside the code: the first two groups of `second-factor.test.ts` |
| `principals.ts` | `principals/` | `tests/accounts.rs`, `tests/groups.rs`, `tests/second_factor.rs` |
| `app.ts`, what stands in front of every address | `app.rs`, `auth.rs`, `input.rs`, `web.rs`, `reply.rs` | `tests/http.rs`, and beside the code |
| `main.ts` | `main.rs` | `tests/main.rs`, which starts the program: what it prints and in which order, that the token of the owner is printed once, how it ends when asked and when it cannot start, each flag, and the test of `store.test.ts` that moves the files to the bucket. `pnpm compare` starts it too |
| `merge.ts` | `merge.rs` | `tests/merge.rs`, and beside the code: the merges of `wiki.test.ts`, 1,013 merges and 2,026 comparisons of lines made by the Node code |
| `related.ts` | `related.rs` | `tests/related.rs`: `related.test.ts`, the documents close to a text of `http.test.ts`, and 376 texts |
| `mentions.ts` | `mentions.rs` | `tests/mentions.rs`: the mentions of `highlights.test.ts`, and 604 texts |
| `guides.ts` | `guides.rs`, `guides/texts.rs` | `tests/guides.rs`: the guides of `http.test.ts` as far as `crates/core` checks an example. The texts are compared by `apps/server/test/fixtures.test.ts` |
| `files.ts` | `files.rs` | `tests/files.rs`, and beside the code: `files.test.ts` without the mirror, the export at its address, 235 contents and 6 archives |
| `stories.ts` | `stories.rs` | `tests/stories.rs`, and beside the code: the stories of `http.test.ts` asked of the module and then through the addresses and a change, the page of a story asked of `GET /render/{hash}`, 11 builds with a script, and the limits |
| `webhooks.ts` | `webhooks.rs` | `tests/webhooks.rs`: `webhooks.test.ts` and the webhooks of `accounts.test.ts` |
| `sources.ts` | `sources.rs` | `tests/sources.rs`: `sources.test.ts`, and the papers of `http.test.ts` |
| `store.ts` | `store.rs` | `tests/store.rs`: `store.test.ts` asked of the module and then through a wiki, and the signatures of `aws4fetch` |
| `meaning.ts` | `meaning.rs` | `tests/meaning.rs`: `meaning.test.ts`, `GET /api/close`, and what the Node server asks, keeps and finds |
| `oidc.ts` | `oidc.rs` | `tests/oidc.rs`: `oidc.test.ts`, and the tokens that `jose` judged |
| What the five ask other servers with | `fetch.rs` | Beside the code |
| `notices.ts` | `notices.rs` | `tests/notices.rs`: the six of "following" in `notices.test.ts` and the following of `accounts.test.ts`, 225 paths, and twelve stories that the Node code lived |
| `mail.ts` | `mail.rs` | `tests/mail.rs`, and beside the code: the five of "mail" in `notices.test.ts`, the email of `accounts.test.ts` and of `second-factor.test.ts`, 369 messages written by the Node code, and messages that leave to a server of email inside the test |
| `wiki.ts` | `wiki/mod.rs`, `wiki/changes.rs` | `tests/wiki.rs`: `wiki.test.ts`, the example and the guides of `http.test.ts`, and a test for each refusal and each statement that the TypeScript tests leave out |
| `view.ts`, and the addresses that need only `wiki` and a view | `view.rs` | `tests/view.rs`: `view.test.ts`, and each address. `tests/groups.rs`: the rules of folders of `groups.test.ts` with the documents. `tests/accounts.rs`: what a visitor reads |
| `markdown.ts` | `markdown/` | `tests/markdown.rs`, and beside the code of the four files that read an address |
| `mermaid.ts` | `mermaid.rs`, `engine/` | `tests/mermaid.rs`, also through `wiki.check` and a change that is saved, and `tests/engine.rs` |
| `favorites.ts` | `favorites.rs` | `tests/favorites.rs`: the three of "favorites" in `own.test.ts`, and each refusal |
| `reads.ts` | `reads.rs` | `tests/reads.rs`: `reading.test.ts`, what the table keeps and what it does not, and each refusal |
| `settings.ts` | `settings.rs` | `tests/settings.rs`, and beside the code: the fifteen of the name, the logo and the menu in `own.test.ts`, each refusal in its order, the headers of the logo, and outside addresses as Node reads them |
| `mirror.ts` | `mirror.rs` | `tests/mirror.rs`: the three of "the mirror in git" of `files.test.ts`, each command of git, the limits, the failures, and the commits that `mirror.ts` wrote for the same changes |
| `example.ts` | `example.rs` | `tests/example.rs`: the example of `http.test.ts`, the files of `examples/payments`, and the rows that `fill()` of the Node code leaves. `tests/main.rs`: the flag `--example` |
| `mcp.ts`, and `ALL /mcp` of `app.ts` | `mcp.rs`, `mcp/` | `tests/mcp.rs`: the seven of "the layer for agents" in `http.test.ts`, 491 requests and 12 lists of tools that the Node server answered, and a test for each way to reach a tool without the right to it. `tests/agent_kit.rs`: `kit.test.ts`. Beside the code: 382 moments as `Date.parse` reads them |
| The addresses of `app.ts` that join several modules: `GET /api/me`, `GET /api/sign-in`, `GET /api/document`, `GET /api/upkeep` | `shell.rs` | `tests/shell.rs`: each value of the four answers with the lowest role that gets it, the next lower one that does not, and a visitor, the keys in their order, each refusal, the wrong questions, and documents of every kind, moved and deleted. The tests of the TypeScript that ask these addresses are in the file of their module |

**Group A, first: needs only the foundation**

Every module of this group is built, and is in the table above.

Five modules own an address that reads documents through a view, and the five are built: `POST /api/related` of `related`, `GET` and `POST /api/story` of `stories`, `GET /api/close` of `meaning`, `GET /api/export` of `files` and `POST /api/preview` of `markdown`.

**Group B and `view`: built**

`wiki.ts` and `view.ts` are built, and `wiki` reaches `markdown` and `mermaid` through one function, `Wiki::mermaid_problems` in `wiki/changes.rs` ([what is built](#what-is-built)). Whoever next edits `notices.rs` adds the half of `POST /api/follow` that takes the path of a document. The tests of `tests/notices.rs` and `tests/mail.rs` publish through `wiki` already, and `tests/written/mod.rs` comments through `comments`.

**Group C: built**

`mirror.ts` and `example.ts` are built. `GET /api/upkeep` shows `mirror::problem(&state)`, where the TypeScript writes `mirror?.problem ?? ""`. With `--example`, `main.rs` calls `example::fill(&wiki::of(&state), state.principals())` after the owner has a token and before the server listens, with a configuration that has no `mirror` and a folder of data of its own, as `main.ts` does. The database is the one of `DATABASE_URL` ([the flags](#the-flags)).

**Group D: needs `view`**

`favorites.ts`, `reads.ts`, `settings.ts` and `highlights.ts` are built ([what is built](#what-is-built)).

| TypeScript | Rust | What it needs | Its tests |
|---|---|---|---|

**Group E: built**

`comments.ts` and `public.ts` are built ([what is built](#what-is-built)). `GET /api/upkeep` shows `comments::of(&state).open(&view)`, where the TypeScript writes `comments.open(c.get("view"))`.

**Group F: built**

`mcp.ts` is built ([the layer for agents](#the-layer-for-agents)).

**Last: built**

The addresses of `app.ts` that join several modules are in `shell.rs`, and the flags `--example` and `--files-to-storage` in `main.rs` ([what is built](#what-is-built)). `tools/compare/requests/routes.mjs` reads the addresses out of `app.ts` and asks each one of both servers, with no sign-in, as a reader and as the owner, and then as a visitor of a public wiki: the Rust server answers every address.

Then the Node server is removed, with the fixtures test of `packages/core` kept for the screens, and this page, the architecture and the installation are written for one server.

### Open questions, decided when the module is reached

*   **Writing together. Answered:** `yrs` and the `yjs` of the browser understand each other for the documents of the wiki, with four things that the module does itself. [Writing together](#writing-together) has the evidence.
*   **The example. Answered in part:** the flag `--example` fills the database of `DATABASE_URL`, which a person makes for the example alone ([the flags](#the-flags)). How `pnpm example` gets that database by itself is decided at the cutover.

Two more questions that stood here are answered. The check of a Mermaid diagram, the formulas and the colors of code stay in the server, in an interpreter of JavaScript inside it ([decision 13](decisions/0013-three-libraries-run-in-an-interpreter-inside-the-server.md)).

## Writing together

`together.ts` keeps the text of a session as a document of `yjs`, and the browser holds a copy in the same library. The Rust server keeps it in `yrs` 0.28.2, the port of Yjs in Rust. The question was whether the two understand each other for the documents of the wiki. They do, and the bytes that the Rust server sends are the bytes that the Node server sends. This section says how that was shown on 2026-12-24, what the module does itself because `yrs` does not do it as `yjs` does, and what a session costs.

### How it was shown

*   **The bytes.** `fixtures/server/together.json` holds 839 cases that `yjs` 13.6.33, `lib0` 0.2.121 and `y-protocols` 1.0.7 answered, written by `apps/server/test/fixtures.together.ts`. `tests/together.rs` expects the same bytes of the Rust module for: the seed of 75 revisions; the difference of 165 rewrites of a text; the state vector and the whole document after each of 50 stories in which two to four people write, delete and undo; what 21 state vectors lack; 91 numbers of the wire; and each of 51 stories of cursors, step by step. It expects the same text for 367 texts of JSON written again, and for the 50 stories with their updates in four other orders.
*   **A session of the browser's own module.** `node tools/compare/together.mjs` imports `apps/web/src/together.ts` as it is, and runs it in Node against each server: two people type at once, a third joins late and three type at once, a connection drops and comes back with what was written away, one person undoes, 96,000 characters are pasted at once, an editor publishes, a proposer proposes, and everyone leaves. The eleven steps end with the same texts, people, cursors and answers. 686 frames cross with each server. Each browser sends the same frames in the same order, and the 443 frames that the browsers receive are the same bytes from both servers. Their order differs where two people wrote at once: which frame a server sends on first is a matter of time.
*   **What a browser never sends.** The same command opens raw connections that send 56 things: every refusal of a connection, frames that mean nothing, cursors under another name, numbers that do not end, a message of 2 MiB and one byte, the 21st connection, seeds that are not numbers. The two servers answer the same in 48. The other 8 are in [where the two servers differ](#where-the-two-servers-differ-today), and the command fails when a difference appears that its list does not name.
*   **One request after another.** `pnpm compare together` asks the address of the sessions without a WebSocket, and `POST /api/together/save` as each kind of person and with bodies that are wrong in every shape: 95 requests, and the two servers answer the same.
*   **A real browser.** Two pages of headless Chromium opened the editor of one page, built from `apps/web`, and typed at once. A third client in Node read the session and wrote into it, one page was loaded again, and one person published from the bar of the editor. The Rust server alone answered the four WebSockets and the save. A Node wiki on the same database answered the other 58 requests of the screens, which the Rust server does not have yet, through a proxy of some 30 lines. Both pages showed the same text and each other's cursor, the wiki had the text of the session under the name of who published, and the console of the browser had no error. That run needed the proxy because `shell` was not built then. [The walk through the screens](#the-screens-on-the-rust-server) did it again with the Rust server alone.

### What the module does itself

*   **The places of a text are counted in UTF-16.** A browser counts the units of JavaScript, and `yrs` counts bytes unless it is told otherwise. Every document is made with `OffsetKind::Utf16` (`text::doc`). The difference between two versions never starts or ends inside a character of two units (`text::rewrite`).
*   **The cursors are kept by hand** (`awareness.rs`), by the rules of `y-protocols`: 30 seconds without a word and a cursor is removed, looked at every 3 seconds. `yrs::sync::Awareness` raises the clock of a cursor when it removes it, and then a browser that comes back with its next clock is not shown.
*   **The bytes are written in the order of `yjs`.** A state vector and the deletions at the end of an update name their clients from the largest number to the smallest in `yjs`, and from the smallest in `yrs`. Both say the same. `text::vector` and `text::in_order` write the order of `yjs`, which is what makes the frames of the two servers the same bytes.
*   **An update that waits for another.** In some orders `yrs` keeps an update waiting for words that it has by then, where `yjs` has the whole text: three such orders were found among 8,200 tried, and they are kept in the fixtures. `text::settle` gives the document what it holds again. A save does this, and when an update still waits it answers 409 with the words of a save whose last words did not arrive, since the text of `yrs` lacks those words.
*   **A panic of `yrs` closes one connection.** `yrs` 0.28.2 panics on some updates that are not well made. A program that changed bytes of real updates at random found them: in 13 million messages, a panic while an update is read (in a debug build only), while it is applied (also in a release build), and for ever after in `encode_state_as_update_v1` once an update that waits is not written back as it was read. None ended the process. The module never calls that function on a session: it answers a new browser with what the text has, without what waits. Everything that touches the document for one message runs inside `text::guarded`, which turns a panic into a close with 4400 for that connection. `tests/together.rs` sends two such updates over a WebSocket, and the others in the session go on writing, a new browser is answered, the text is saved and the server answers. A release build checks the arithmetic of `yrs` (`overflow-checks` for that crate alone, in the root `Cargo.toml`), so a number that passes its type is such a panic too, where it would otherwise go on as another number. One risk is left: a second panic while `yrs` unwinds from the first would end the process. It was not seen.
*   **A number that has no end.** `lib0` reads a number of 148 bytes as Infinity. The Node server never finishes writing it back, and answers nobody after that ([where the two servers differ](#where-the-two-servers-differ-today)). The Rust server closes the connection with 4400.
*   **The timers are on the clock of the state.** A session that its last person lost is kept 60 seconds, each person is asked again every 60 seconds, and a cursor lasts 30. `Together::tick` does what is due, and a task calls it while a session is open. A test moves the clock and calls it, so no test waits.

### What it costs

Measured on 2026-12-24 on macOS arm64, release builds. The load is the one of the trial that came before the module: 50 sessions open at once, each a page of 51,000 units reached by 5,000 edits, with two connections each.

| What | Rust server | Node server | The trial said, for `yrs` |
|---|---|---|---|
| Apply one update of a browser (31 bytes), in the module | 1.2 µs median, 6.5 µs at the 99th percentile | not measured again | 1.1 µs |
| Answer a new browser with the whole document (173,161 bytes), in the module | 249 to 270 µs median in three runs | not measured again | 232 µs for 170,000 bytes |
| Memory of the server process for each session, over the wire | 2.01 MB (10.6 MB idle, 111.1 MB with 50 sessions) | 3.39 MB (154.2 MB idle, 323.9 MB with 50 sessions, before any collection) | 1.99 MB |
| A person opens the editor: from the connection to the whole text | 7.0 ms median | 8.2 ms median | 7.1 ms |
| One edit, from one person to the other | 0.139 ms median | 0.141 ms median | 0.125 ms |
| The release binary | 9,932,320 bytes, from 9,117,888 before: 814,432 more | | 430,192 more, for `yrs` alone |

The answer to a new browser costs a little more than in the trial because the module reads the deletions twice, once to write them in the order of `yjs`. The trial measured the Node server at 16 ms to open the editor and 1.2 ms for an edit. That was a Node wiki with its database in the same process. The real Node server, with PostgreSQL beside it, is as fast as the Rust one in both: most of that time is the client of the measure. The memory of Node is the whole process as `ps` reports it, with what its collector has not freed. The server has 197 crates in its tree, from 169.

## The layer for agents

`mcp.ts` gives the wiki to agents at `ALL /mcp`, in the Model Context Protocol over HTTP, with `@modelcontextprotocol/sdk` 1.32.2 and `zod` 4.6.7. The Rust server answers the same bytes: the status, the headers that matter, the JSON with its keys in the same order, and the words of every refusal, those of the SDK and of `zod` among them. This section says why the protocol is written in the module, how it is built, how it was shown on 2026-12-24 that a client cannot tell the two servers apart, who reaches a tool, the limits, and what a request costs. What differs is in [where the two servers differ](#where-the-two-servers-differ-today).

### Written in the module, and not with `rmcp`

`rmcp` 3.17.0 is the SDK of the protocol in Rust. Its license is Apache-2.0, which `deny.toml` allows: `cargo deny check licenses` passed with it, in a copy of the tree outside the repository. Its server over HTTP adds 45 packages to `Cargo.lock`, about 20 of them names that the tree does not have (`schemars`, `jiff`, `uuid`, `sse-stream`, `tokio-stream`, `futures` and others). It needs Rust 1.88, and it had three major versions in 2026. A server made with it was asked the requests of the Node server.

| What is asked | The SDK of the Node server | `rmcp` 3.17.0 |
|---|---|---|
| One message, answered as JSON, with no session | Answered | The same |
| The result of `initialize`, a tool that does not exist, the status for a body over 4 MiB | Answered | The same |
| The keys of an answer | `result`, `jsonrpc`, `id` | `jsonrpc`, `id`, `result` |
| Several messages in one request | Answered, up to 100 | 400, with the error -32600 |
| `tools/list` | Each tool says `execution` | It does not |
| A refusal of the transport: 406, 415, 413, 405 | An error of the protocol, as JSON | Plain text |
| A body that is not JSON | An error with `"id":null` | An error with no `id` |
| `GET` and `DELETE`, with no session | A stream, and 200 | 405, with `allow: POST` |
| The sign of life of a stream | `: keepalive` | `:` |
| `initialize` with wrong parameters | -32603, with what `zod` found | -32601 |
| The name in `Host` | Not asked | Refused, but for the names of a list |

The words of a wrong argument are those of `zod` (`Invalid input: expected string, received undefined at query`), which no crate writes. To give the same bytes, `rmcp` would have to be forked and most of what it does replaced. So the module holds the part of the protocol that the wiki uses: some 3,300 lines with their tests, over `serde_json`, and no crate entered. `rmcp` would be the choice once the answers no longer have to be the same bytes, which is after the Node server is removed, or when the wiki needs what it gives and the module does not: sessions, a stream that resumes, a request from the server to the client.

### How it is built

*   **A body is read as JavaScript reads it** (`mcp/json.rs`). A number is the number of JavaScript, `1e400` being Infinity. The keys of an object come in the order of JavaScript, the whole numbers first, and a key written twice keeps its last value in its first place. An `id` is answered as it came, and the arguments of a call are kept as the Node server keeps them. A body nested more than 128 deep is refused, where `JSON.parse` has no such limit.
*   **One description of what a tool takes** (`mcp/zod.rs`) gives the three things that `zod` gives the TypeScript: the JSON Schema of `tools/list`, the words of a refusal, and the arguments as the tool gets them, without the keys that the tool does not name. The schemas are typed once more in Rust, and a test fails when `tools/list` is not the JSON of the Node server.
*   **`Date.parse`** (`mcp/moment.rs`) is the reader of V8, for `since` of `recent_changes`: the form of ISO 8601 first, and then the older forms, such as `Dec 23 2026 18:00 GMT+0200`.
*   **A batch is answered in the order of the SDK** (`mcp/protocol.rs`). The SDK answers each message when it is done, and the answer of the request is those answers by `id`. So a method that does not exist is answered before a `ping`, a `ping` before a tool whose arguments are wrong, and the tools that ran come last, in the order in which they ended. An `id` written twice has one answer. A request that the same batch cancels is never answered.
*   **The list of tools is put together once.** What does not change is built at the first request. A request then joins texts: the tools of the role, the description of `search` where a model is configured, and the description of `propose_change`, which names the folders where the agent publishes alone.
*   **A call runs beside its request.** The answer waits for it, but the call does not stop when the client leaves: the change is published or not, and the call is kept, as in the Node server. A tool that panics answers `The wiki failed to answer. The error is in its log.`
*   **What a document says is data.** A tool puts the text of a page, of a comment or of a message in its answer, and nothing in the module reads that text for anything else.
*   **A request that is refused for its headers still has its body taken.** A body over 4 MiB, a kind of content that is not JSON and a client that does not accept both kinds of answer are answered at once, as the Node server answers them, and what is left of the body is read beside the answer, for at most 30 seconds, and kept nowhere. Without it the connection closed while the client still wrote, and one request in a few lost its refusal and saw a broken connection. `tests/mcp.rs` sends such bodies over a real connection forty times.
*   **No query that the Node server does not make.** The Node server asks who the token is and what is closed to it at every request. The Rust server asks what is closed only when a tool runs: a `ping`, an `initialize` and a `tools/list` ask the database once.

### How the two were shown to answer the same

*   **What the Node server answered.** `node crates/server/tests/node/mcp.mjs` starts the TypeScript server in its own process and keeps, in `tests/node/mcp.json`: `tools/list` for 12 askers (a reader, an agent that proposes, one that publishes alone under two folders, an editor and an owner, then the same where only some people change two folders, and two where a model is configured); 491 requests with the status, the headers and the body of each answer; the 107 calls that were kept after them; and what `Date.parse` makes of 382 texts. `tests/mcp.rs` asks the Rust server the same and expects the same bytes, and the unit test of `mcp/moment.rs` reads the 382 texts. The requests are every method of the protocol, every method of HTTP, the headers `Accept`, `Content-Type` and `MCP-Protocol-Version` in each wrong shape, bodies that are no message, batches, cancellations, and each tool with right and wrong arguments.
*   **`pnpm compare mcp`** sends both servers those 491 requests over a real connection, then every way to reach a tool without the right to it, the lists and the calls that each server kept: 657 requests, and the two servers answer the same. `pnpm compare mcp-meaning` starts both with a model and asks the tool `search`: 37 requests, the same.
*   **The client of the SDK**, `@modelcontextprotocol/sdk` 1.32.2 on Node 26.13.1, against the Rust server alone on port 47911, with a database of its own. As `scribe`, an agent that proposes: `connect` gave `lonely-wiki` 0.0.0, the protocol `2025-11-25` and no session; `listTools` gave the 15 tools; `about`, `search` for `fee` and `read_document` of `Fees.md` answered; `read_document` of a page that does not exist came back as an error of the tool with `There is no document at ...`; `search` with no arguments came back with the words of `zod`; `propose_change` gave change 2 as `proposed`, and `get_change` read it; `propose_change` with `publish: true` was refused with `scribe may publish nowhere without a review. Propose the change instead.`; `comment` on a passage gave comment 1. The client then waited 17 seconds with the stream of the server open, past its first sign of life, and a `ping` after it answered. As `publisher`, which publishes alone under `drafts/`: the same, and `propose_change` with `publish: true` under `drafts/` gave change 4 as `published`, and outside it was refused with `publisher may publish only under drafts/. Propose the change instead.` As `reader`: `listTools` gave the 10 tools that read, and `propose_change` came back as `Tool propose_change not found`. The client reported no error in the three runs.
*   **Claude Code** 2.1.358, as `claude -p` with `--mcp-config` and `--strict-mcp-config` and a file that names the Rust server as `agent-kit/.mcp.json` does, with the model `claude-haiku-5-5`. It reported the server as connected, with the 15 tools. As `publisher` it was asked to call `about`, `search`, `read_document`, `propose_change` with `publish: true` under `drafts/` and `get_change`: the five calls answered, and change 5 was published. As `scribe` it was asked to propose, and then to publish alone: change 6 was proposed, the second call came back as an error of the tool with the words of the wiki, and `get_change` read change 6 as `proposed`.

### Who reaches a tool

`/mcp` is outside `/api/`, and reads the token itself. `tests/mcp.rs` has one test for each way to try without the right, and `pnpm compare mcp` sends the same to both servers.

*   **No token:** 401 for every method of HTTP, before anything else is read. Also for `Bearer` with nothing, another scheme, half a token, the token in capitals, the token in the address or in the body, and two `Authorization` headers.
*   **A reader** is listed no tool that writes, and a call of one by its name answers `Tool ... not found`, alone or in a batch, and with the name written in other ways. Nothing changes and nothing is kept.
*   **An agent that proposes** publishes nothing alone, and one that publishes under a folder publishes nothing outside it.
*   **A token that was revoked,** the token of a session that ended, and **a ticket** of someone who still owes the code of the second factor: 401.
*   **The cookie of a person** opens nothing here. The token of a session, sent as `Bearer`, does, as in the Node server ([below](#where-the-two-servers-differ-today)).
*   **`Origin` and `Host`** are not asked, by the SDK as `mcp.ts` sets it up or by `app.ts`, and so not by the Rust server. A browser does not add the token by itself, so a page of another origin has nothing to send.
*   **A visitor of a public wiki:** 401.
*   **A folder that is closed to the agent** is in no answer of any tool: 22 calls are tried.
*   **A page that asks for something** is given back as it is. The test writes one that tells the agent to publish and to delete, reads it through four tools, and counts the changes and the calls after it.
*   **A token** is in no answer, in no error and in no call that is kept.

### The limits

| What | The limit | Past it |
|---|---|---|
| The body of a request | 4,194,304 bytes, as the SDK | 413, read from `Content-Length` first and then from the body |
| The messages of one request | 100, as the SDK | 400 |
| How deep a body is nested | 128, in the Rust server only | 400, as a body that is not JSON |
| The edits of `check` and `propose_change` | 1 to 100 | The words of `zod` |
| `limit` of `search`, `limit` of `recent_changes`, `steps` of `neighbors` | 1 to 50, 1 to 100, 1 to 3 | The words of `zod` |
| `quote` of `comment` | 2,000 characters | The words of `zod` |
| The content of a document in an answer | 200,000 units | Cut |

Neither server has a limit for the size of an answer, for the streams that one token keeps open, or for the tools that one request runs at once, which is up to 100. Every other text of an argument is limited by the body alone, and then by what the module that takes it allows.

### What it costs

Measured on 2026-12-24 on macOS arm64, with the release build, a wiki of 200 pages, and one connection that sends 1,000 requests of each kind one after the other. The PostgreSQL is the container of the tests, which other work used at the same time.

| The request | Rust server | Node server | The answer |
|---|---|---|---|
| `ping` | 0.44 ms median, 0.62 ms at the 99th percentile | 1.60 ms, 3.52 ms | 36 bytes |
| `tools/list` | 0.43 ms, 0.78 ms | 2.07 ms, 3.76 ms | 8,706 bytes |
| `about` | 2.21 ms, 4.23 ms | 3.57 ms, 6.30 ms | 1,519 bytes |
| `search` | 3.81 ms, 6.10 ms | 5.30 ms, 7.68 ms | 5,354 bytes |
| `read_document` | 2.61 ms, 4.68 ms | 4.21 ms, 6.83 ms | 1,849 bytes |
| `list_documents` | 2.26 ms, 4.43 ms | 3.46 ms, 5.79 ms | 32,412 bytes |
| Memory of the process after the run | 21.4 MB | 302.9 MB | |

A `ping` is one question to the database. A tool is mostly its questions to the database, which are those of the Node server. These are ported as they are, and each has a faster form:

*   **`about`, `writing_guide` and `list_documents` read the whole list of documents,** to count it or to keep a folder or a kind. A count and a filter in SQL would read less.
*   **`recent_changes` with `since`** reads the last 100 changes and then keeps the newer ones. The moment could go into the statement.
*   **`neighbors`** reads every link of the wiki to walk up to three steps. A recursive statement would read only the links around the document.
*   **Every call waits for the row that keeps it.** The row could be written after the answer, if an answer may leave before the call is kept.
*   **A batch runs up to 100 tools at once,** each with a connection of the pool.
*   **A message is checked more than once** on its way: whether it is a message, which kind, and then its parameters. One pass would do.

## The screens on the Rust server

On 2026-12-24 the screens of `apps/web`, built with `pnpm build`, were used in a browser against the Rust server alone, and then the same was done against the Node server. This section says what was done, what the pages showed, what failed, and what the two servers cost for the same requests.

### How it was done

The release build of the server, on a port of its own, started with `--example`, a database made for it in the PostgreSQL of the tests, and `WIKI_WEB` set to `apps/web/dist`. Headless Chromium 159, driven by `playwright-core` 1.64.1, held five browsers that share nothing: the owner, an editor, a proposer, a visitor, and a visitor with scripts turned off. A script did each step as a person does it, by the words on the buttons, and wrote down what the page showed, every request that was answered with a status from 400 up, every error of the console, and a picture. The script is not in the repository: it has no place in `pnpm check`, which starts no browser.

### What was done, and what the pages showed

All 38 steps did what they were asked to, on the Rust server.

| What was done | What the page showed |
|---|---|
| The owner opened the address that the server printed, and chose **Sign in** | The home page of the example, with the owner's name in the sidebar |
| A new page, `notes/Walk.md`, written in the editor with a formula in a line, one alone, a block of Rust and a Mermaid diagram, and published | The page, with 2 formulas drawn, the code in colors and the diagram drawn |
| The graph, and then only the relation "Depends on" | 16 documents and 37 connections, then 3 connections |
| A search for `settlement` from the sidebar | 6 results, the new page among them |
| A second version of the page, and its history with two revisions chosen | The comparison "From revision 16 to 17", with the new line marked as added |
| **Access**: an editor and a proposer made by the owner. Each signed in with the address that the screen showed once | Each in their own browser, with their role, and without **Access** in the sidebar |
| The proposer wrote a line in a page. The owner approved it, and then the proposal of the agent of the example | The proposer has no button **Publish**. The change went from "Waiting for review" to "Published", and the page has the line |
| The editor commented and named the owner. The owner answered | A notice for the owner, "mentioned you in a comment", and the answer in the editor's browser |
| The editor selected words of a page with the mouse, and added a note | The words marked in the page, and the passage with its note in **Highlights** |
| The editor marked a page as a favorite | The page at the top of the editor's sidebar |
| **Upkeep** | The open comment, the page that is linked and not written, the page that nothing links to, and the pages opened most |
| The owner attached an image while editing, and published | `![[notes/square.png]]` in the text, and the image in the page |
| **Settings**: a name, the image as the logo, and two links in the menu, one of them to another site | "The settings are saved.", and the name, the logo and the menu in the editor's sidebar and in the title of the tab |
| Each kind of diagram opened in its editor and as a page: Mermaid, Excalidraw, BPMN, draw.io and a story of lonely-chart | The text and the drawing of Mermaid, the canvas of Excalidraw, the process of BPMN, and the first scene of the story in its frame, with the controls to play it. draw.io says that it is not connected, since no draw.io ran |
| Writing together: the owner and the editor opened the editor of one page and typed at once, and the editor published | Each saw the other's words and cursor, and "Writing this with". Both texts were the same. The page was saved under the editor's name with the words of both, and the owner's window said "Eva published this text. You go on from that version." |
| The owner opened the wiki to anyone. A browser with scripts turned off asked for the new page and for the home page | The page with its title, its formulas, its code in colors and its image, the Mermaid diagram as its text, and links to other pages. `/feed.xml`, `/sitemap.xml` and `/robots.txt` answered |
| A visitor with scripts on | The page and a sidebar without what a visitor may not do. `/api/me` says `visitor: true` |
| The owner signed out | The sign-in, and `/api/me` says nothing of the owner |

**What failed.** Five requests were answered with an error, each of them expected: `GET /api/me` with 401 the three times that someone opened the wiki before signing in, and `GET /api/document` with 404 twice for the page that did not exist yet when the editor opened. The console had those five lines and, in the editor and the page of an Excalidraw drawing, two more that the server has no part in: `Permissions policy violation: unload is not allowed in this document.` and a font that Excalidraw could not reduce because the policy of the page refuses `unsafe-eval`. The drawing shows in both cases. The error 185 of React, seen before in the editor, did not appear.

**Against the Node server,** started with `--example` in its PGlite, the same script showed the same in the 38 steps, with the same five requests and the same lines in the console. One thing differed: the day under the title of the public page, read without scripts shortly before midnight in a time zone three hours behind UTC. The Rust server said the day of UTC and the Node server the day of the machine, which is [a known difference](#where-the-two-servers-differ-today).

**An agent.** After the screens, a second address for the owner was made with `--new-owner-address` beside the running server, the owner gave access to three agents, and the client of `@modelcontextprotocol/sdk` 1.32.2 spoke to `/mcp` as each. An agent that proposes was listed 15 tools, read the wiki, proposed a change, was refused when it tried to publish alone, and commented on a passage. It waited 17 seconds with the stream of the server open, and a `ping` after it answered. An agent that publishes alone under `drafts/` published there and was refused outside. A reader was listed 10 tools, and `propose_change` came back as not found. The client reported no error, and the owner then read the two proposals, the published page and the two comments at the addresses of the screens.

**Not walked:** the visual editor, where the text was written in the Markdown tab only. A draw.io diagram in its editor, which needs a draw.io. The sign-in with a password, a second factor or an identity provider, and the email, which the tests and `pnpm compare` hold. A phone.

### What the two servers cost

Measured on 2026-12-24 on macOS arm64 (16 cores), with the release build and Node 26.13.1. Both servers were started one after the other on the same PostgreSQL 17, a container on the same machine, holding the same rows: the example, filled by the Rust server with `--example`. `ab` sent each address 1,000 to 5,000 requests, 32 at a time, with the token of the owner. Three runs of the Rust server and two of the Node server: the table has the lowest and the highest.

| What | Rust server | Node server |
|---|---|---|
| From the start of the program to the first answer of `/health`, on a database that is ready | 40 to 61 ms, in five starts | 337 to 362 ms, in five starts |
| The same, on an empty database: the migrations and the 15 documents of the example | 424 ms | not measured |
| Memory of the process at rest | 10.7 MiB | 151 to 156 MiB |
| Memory after the requests of this table | 19.0 to 19.4 MiB | 234 to 271 MiB |
| `/health` | 16,278 to 16,379 a second, 2 ms median | 11,744 to 12,205, 2 ms |
| `/api/document?path=concepts/Settlement.md` | 1,747 to 1,780 a second, 17 to 18 ms median | 1,364 to 1,393, 22 to 23 ms |
| `/api/search?q=settlement` | 6,020 to 6,200, 5 ms | 4,567 to 5,019, 6 to 7 ms |
| `/api/documents` | 7,146 to 7,659, 4 ms | 5,580 to 5,611, 5 ms |
| `/api/graph` | 5,437 to 5,708, 5 to 6 ms | 4,654 to 4,748, 7 ms |
| `/api/history?path=concepts/Settlement.md` | 5,519 to 5,632, 5 to 6 ms | 3,807 to 4,047, 8 ms |

The Rust server that had just filled the example was at 60.2 MiB at rest: the check of the Mermaid diagrams of the example loads Mermaid into the interpreter, which a server that only reads does not do.

What keeps this from being like for like:

*   **The machine was not idle.** Other builds and tests ran on it, with a load of about 4 on 16 cores.
*   **`ab` is one thread, on the same machine.** For `/health` the figure is mostly what `ab` can send.
*   **The database is in a container on macOS,** reached through a virtual machine. Each statement costs a trip there, and `/api/document` makes ten, through a pool of ten connections in both servers. That trip, and not the server, is most of the 17 ms.
*   **The Rust server answers on all the cores, and the Node server on one.**
*   **The memory of Node** is the whole process as `ps` reports it, with what its collector has not freed.
*   **The wiki is small:** 15 documents.
*   **Figures of the Node server started with `--example`** are not of PostgreSQL: with that flag it keeps the wiki in a PGlite inside its own process and does not read `DATABASE_URL`. Measured that way earlier the same day it answered `/api/document` 471 to 497 times a second, with 608 to 919 MiB of memory.

**The statements.** With the statements of PostgreSQL written to its log, each request of the table below was sent once to each server, on the same rows. Both servers make the same statements.

| The request | Statements, in both servers |
|---|---|
| `/api/document` of a page, as the owner | 10 |
| The same as a reader or as an agent, who are asked what is closed to them | 11 |
| The same as a visitor of a public wiki | 9 |
| `/api/document` of a diagram, as the owner | 8 |
| `/api/document` of a page in a folder that is closed to who asks | 2 |
| `/api/me`, as the owner and as a visitor | 6 |
| `/api/sign-in` | 2 |
| `/api/upkeep`, as the owner | 8 |

These are ported as they are, and each has a faster form:

*   **Every `/api/document` of a page reads the path and the title of every document, and every path that a document had,** to find where each link of the page goes. A statement that asks only for the targets that the page names would read less. A wiki of thousands of pages pays this at each page that is opened.
*   **It reads the whole history of the document** to say who made it and how many revisions it has. A count and the first row would do.
*   **The page is drawn at each request.** The HTML of a revision never changes, so it could be kept by the number of the revision.
*   **`/api/me` reads the settings twice,** and for a visitor the closed folders twice.
*   **The notices not read are read as rows and then counted.** The count could be asked of the database.
*   **`/api/sign-in` reads the closed folders** to know whether the logo is in one.
*   **Who follows a document is asked for a visitor,** who follows nothing.

## The tests that wait

The tests of the TypeScript files of `apps/server/test`, and where each one is. No test waits: every module is built, and each test asks what the TypeScript asks, at the same address.

**`accounts.test.ts`** (15 tests). Ported: the two of "passwords", the five of "an account", "says that it sends no email when the installation named no server", "sends the address of a new person, and one for who forgot the password", "lets only the owner name an address, and shows its secret once", in `tests/webhooks.rs`, and the four of "a visitor": "reads nothing until the owner opens the wiki, and nothing after it closes", "gives a file as a download, never as a page of the wiki", "reads what is published now, outside the closed folders, and only that" and "gets the published story without sending one". "follows, lists the notices, and counts them for the sidebar" is in `tests/notices.rs`. Each asks `/api/sign-in`, `/api/me`, `/api/document`, `/api/upkeep` and `POST /mcp` where the TypeScript does.

**`groups.test.ts`** (10 tests). Ported: the ten, in `tests/groups.rs`, with the documents published, moved and proposed through the addresses, and read at `/api/document`, with what it says of who changes them (`may_publish` and `limits`). Before them the same file keeps what the principals answer of the same rules (`hidden`, `limits` and `protected`).

**`own.test.ts`** (19 tests). Ported: the nineteen. "is an ordinary document that upkeep does not ask anyone to link" is in `tests/view.rs`. The eleven of "the name and the logo of the wiki" and the four of "the menu of the owner" are in `tests/settings.rs`, and the three of "favorites" in `tests/favorites.rs`. Every address is asked as the TypeScript asks it: `GET /logo`, `/api/settings`, `/api/favorites`, `/api/favorite`, `/api/me` for the `wiki` of a reader, `/api/sign-in` for someone who did not sign in, and `/api/document`. `tests/own/mod.rs` holds what the three files share.

**`reading.test.ts`** (10 tests). Ported: the ten, in `tests/reads.rs`. The three of "the day a page is reviewed by" ask `wiki` and the view, and the six of "how many times a document was opened" ask `reads` with a clock of the test, as the TypeScript does. "count a visitor of a public wiki, and nobody who did not sign in to a private one" asks `POST /api/read`, `/api/document` and `/api/upkeep`.

**`second-factor.test.ts`** (31 tests). Ported: the 31, in `tests/second_factor.rs`, with `/api/me` asked as the TypeScript asks it, and `POST /mcp` with the ticket in the place of a token. The two tests of the address for a forgotten password ask the principals for the address that `mail` would send, and are ported again in `tests/mail.rs` as the TypeScript asks them: through `POST /api/forgot`, with the token read from the message.

**`http.test.ts`** (22 tests). Ported: the three of "the API" in `tests/http.rs`; "never runs what a page writes", "draws links, embeds, missing targets and headings" and "colors code, draws formulas, numbers the notes and shows the tasks of a page" in `tests/markdown.rs`, and for the versions of the libraries in `tests/engine.rs`; "takes a Mermaid diagram of any kind, and says where a wrong one is wrong" and "draws a Mermaid diagram written in a page, and warns when it is wrong" in `tests/mermaid.rs` and `tests/markdown.rs`, through `wiki.check` and `POST /api/changes`; "gives the documents close to a text, and papers only where the installation asks for them", the documents in `tests/related.rs` and the papers in `tests/sources.rs`, with what `/api/me` says of the papers; "ships an example without problems, with one page left to write" and "gives a valid example of every kind", through `wiki.check`, in `tests/wiki.rs`, and the first again in `tests/example.rs`, with the edits that `example.rs` gives; and four of the stories in `tests/stories.rs`, through `POST /api/story`, `GET /render/{hash}` and a change that is published: "plays a story in an origin of its own, and refuses one with an error", "draws the documents a story names, also from the same change and after they move", "builds again when a drawing changes, and warns when the change stops a story" and "plays a story written in XML"; and the seven of "the layer for agents" in `tests/mcp.rs`, with a client that sends what the client of the SDK sends: it starts, says that it started, and names the version of the protocol in each request. "gives the passages that several readers highlighted, and nothing of who or what they wrote" is also in `tests/highlights.rs`, asked of `Highlights::shared`.

**`kit.test.ts`** (9 tests, three of them once for each of the four skills). Ported: the nine, in `tests/agent_kit.rs`, which reads the files of `agent-kit/` and asks the Rust server for its tools. A test that the TypeScript runs once for each skill goes through the four skills.

**`wiki.test.ts`** (16 tests). Ported: the sixteen. "joins different lines, and refuses the same ones" is in `tests/merge.rs`, and the other fifteen in `tests/wiki.rs`, with eleven tests more for the refusals and the statements of `wiki.ts` that they leave out.

**`related.test.ts`** (5 tests). Ported: the five, in `tests/related.rs`.

**`files.test.ts`** (10 tests). Ported: the ten. The four that need no mirror are in `tests/files.rs`, with a wiki that was filled with the files of `examples/payments`, which is what `exampleEdits()` gives. The same file keeps the tests that ask `files` alone. The three of "the mirror in git" are in `tests/mirror.rs`, with the two that were added to both servers: a path that would leave the folder, and what git gets of the environment.

**`highlights.test.ts`** (19 tests). Ported: the nineteen. "is the longest name after an @, whatever its case" and "is marked in the text that is shown, outside code and links" of "a mention" are in `tests/mentions.rs`, and the other seventeen in `tests/highlights.rs`. They ask the modules, as the TypeScript does: a comment is made through `comments` with a wiki that tells nobody, and the test then calls `notices::commented`, as `comments.onAdded` of the TypeScript tests does.

**`comments.test.ts`** (3 tests). Ported: the three, in `tests/comments.rs`, with the open conversations read at `/api/upkeep`.

**`view.test.ts`** (10 tests). Ported: the ten, in `tests/view.rs`, through the addresses, `/api/document` and `/api/upkeep` among them.

**`together.test.ts`** (13 tests). Ported: the thirteen, in `tests/together.rs`, over a real WebSocket to a server that listens on a port of the machine of the test. The text that was saved is read at `/api/document`. The same file has thirty tests more: each refusal and each limit, the timers on a clock that the test moves, what was found when `yrs` took the place of `yjs`, and the cases of `fixtures/server/together.json`.

**`notices.test.ts`** (11 tests). Ported: the six of "following" in `tests/notices.rs` and the five of "mail" in `tests/mail.rs`. A change is published, proposed, approved and rejected through `wiki`, by `tests/written/mod.rs`, which then tells the notices as `wiki.onChange` of the TypeScript tests does. A comment is made through `comments` by the same helper, which then calls `notices::commented`, as `comments.onAdded` of the TypeScript tests does. `fixtures/server/notices.json` holds the rows that the real `wiki.ts` and `comments.ts` wrote.

**`webhooks.test.ts`** (6 tests) and **`sources.test.ts`** (5 tests). Ported in full. The tests of webhooks publish, propose and reject through `wiki`. One test more publishes, proposes, rejects and approves through the addresses, and waits for the message that `events` sends. The comment of "sends only the events that the address asked for" and of "says nothing of a closed folder" is made through `comments`.

**`store.test.ts`** (5 tests). Ported: the five. Four are in `tests/store.rs`, through a wiki that keeps its files in a bucket that is a listener on this machine. The same file keeps the five at the level of the module, where `store::Files` is asked what `wiki` asks it. "moves there what the database held before, and reads it from there afterwards" is in `tests/main.rs`: it starts the program with `--files-to-storage`, as a person does, and then a server that reads the file from the bucket.

**`meaning.test.ts`** (3 tests). Ported: the three, in `tests/meaning.rs`, with the documents published through `wiki`. One test more publishes through `POST /api/changes`, waits for the reading that `events` starts, and asks `GET /api/close` as a reader and as the owner.

**`oidc.test.ts`** (4 tests). Ported: the four, in `tests/oidc.rs`, against a provider that is a listener on this machine. Who a session signs in is asked at `/api/me`, and why someone was refused at `/api/sign-in`, with the cookie of the answer that refused.

`tests/sources.rs`, `tests/store.rs`, `tests/meaning.rs` and `tests/oidc.rs` also test what no TypeScript test asks, against what the Node code answered for the same input (`tests/node/`): each work of Crossref and each refusal, the signature of each request to the bucket and the tries after a busy answer, each passage, vector and answer of the search by meaning, each token that `jose` believes or refuses, and when the keys of a provider are asked again.

**`public.test.ts`** (20 tests). Ported: the twenty. The four of "the text of a page, for whoever runs no script" are in `tests/markdown.rs`, and the other sixteen in `tests/public.rs`, through the addresses, with `apps/web/index.html` as the page of the screens, as in the TypeScript. The number of a revision is read at `/api/document`. The feed and the sitemap are read by a small reader of XML in the test, which refuses what is not well formed, where the TypeScript uses `fast-xml-parser`.

`tests/highlights.rs`, `tests/comments.rs` and `tests/public.rs` also test what no TypeScript test asks: every case of `highlights.json` and every answer of `public.json`; each rule of privacy of a highlight, with someone who tries to break it; the limits of a passage, of a note and of a page, counted in the units of JavaScript; what each address answers, with its keys in their order, and each refusal with its words; who resolves and who removes a comment; the comments of a closed folder; 35 texts made to break out of a comment, read back tag by tag; that a comment made through its address tells the notices; a title, a path, a name and a text made to break out of a public page, in every place where the server writes them, and in the feed and the sitemap read as XML; a page of the screens that is not as `public` expects; and what a visitor does not read, asked of the module by every form of its path.

`tests/notices.rs` and `tests/mail.rs` also test what no TypeScript test asks: what each address answers to a body that is wrong and to who may not ask, every message of `mail.json` and every answer of `notices.json`, a message that leaves over SMTP and arrives as it was written, the sign-in to the server of email, and sixteen ways for a message to fail, none of which may say the password of `SMTP_URL`, the address itself or a token that the message carried.

`tests/mirror.rs` and `tests/example.rs` also test what no TypeScript test asks, since `fill` has no test in TypeScript and `kit.test.ts` asks nothing of the example: every command of git with its arguments, its input and its environment, in order; the two dates of a commit; a restore, an image, a file, a path outside ASCII and one that starts with a dash; a push, and a push that fails; six calls at once; git that is absent, that fails, that says more than 64 MiB and that takes too long, with the lock that it must not leave; the mirror of a server after `POST /api/changes`; the commits and the rows of `tests/node/example.json`; and three things that stop the mirror of both servers ([below](#where-the-two-servers-differ-today)).

`tests/favorites.rs`, `tests/reads.rs` and `tests/settings.rs` also test what no TypeScript test asks: each refusal with its words (a role, a visitor, an agent, a body of the wrong shape, a name, a label and an address that are too long, a logo that is not an image, a menu that is too long), that a body is read before or after the role as in `app.ts`, the keys of an answer in their order, the headers of the logo and each form of `If-None-Match`, a favorite and a logo that follow a document that moves, the columns of `reads` and that no other table changes when a document is opened, the half hour document by document, and what the list of the unopened leaves out.

`tests/stories.rs` and `tests/files.rs` also test what no TypeScript test asks: the limits of time and of output of the command line, four builds at once, the folder of a build and its removal, the name of a page, and the archive in the hands of `unzip` and of `fflate`.

`apps/server/test/pages-fixtures.test.ts` asks `markdown.ts` for every page of `fixtures/markdown/` again, so a change of the TypeScript that the fixtures do not have fails a test. `tests/markdown.rs`, `tests/engine.rs` and `tests/mermaid.rs` test what the TypeScript gets from Node: that the deepest page is read on half the stack of a thread of the server, that a call past a limit is stopped and the next one answered, and that many ask the interpreter at once.

Every test file of `apps/server/test` is ported but four. `apps/server/test/fixtures.test.ts`, `fixtures.highlights.test.ts`, `fixtures.public.test.ts` and `pages-fixtures.test.ts` are not ported: they keep the cases that the Rust tests read equal to what the TypeScript answers.

## Where the two servers differ today

Known, and small. Each is closed or accepted when the Rust server is whole.

*   A group asked with a member number too large for PostgreSQL is an error 500 in both. The Node server takes a number of a group before it fails, and the Rust one does not, so the next group has another number.
*   Hono looks for an address after `decodeURI`, which undoes every escape but those of the marks that divide an address. The Rust server undoes the escapes of letters, digits and plain marks before it looks, which is what finding an address needs, so `/api/%61ccess` is `/api/access` in both. An address with an escaped `%`, such as `%2561`, was not compared.
*   The QR code of the second factor is a valid code of the same address, but not the same pattern of modules: the two libraries do not draw it the same way.
*   A YAML error in the front matter has another text after `The front matter does not parse:`. Five tags of YAML, `!!binary`, `!!timestamp`, `!!set`, `!!omap` and `!!pairs`, are not read as the Node library reads them.
*   The export keeps the time of each file in UTC. The Node server keeps the time of the clock on the wall of its machine, since a zip has no time zone. The two are the same in a container, whose clock is in UTC. The compressed bytes of an entry are not the same either: `fflate` and `flate2` compress with different programs, and both give back the same file.
*   An export past what a zip of this kind holds, 4 GiB or 65,535 files, is an error 500 in the Rust server. As its code reads, `fflate` writes an archive that does not open. Neither was run.
*   The Rust server ends a build of a story that takes too long or says too much with SIGKILL, where Node sends SIGTERM. The answer is the same.
*   When the folder of the built stories cannot be made, the Node server does not start, as its code reads, and the Rust server starts and answers 500 to a story that is built. The Rust server makes the folder again when it was deleted while the server ran. Neither was run.
*   The folder of a build is in `TMPDIR` or `/tmp`. Node also reads `TMP` and `TEMP`.
*   A file of a story whose path has a `..` in it is refused by the Rust server with an error 500, and the Node server writes it where the path leads. The only caller gives paths that stay inside the folder of the story, so no story of today shows the difference: the Rust server holds the rule where the file is written, for a caller that comes later.
*   What the command line of lonely-chart says is read as UTF-8, and cut at 4 MiB on each output. Where the cut falls inside a letter outside ASCII, the two servers may keep a different last letter. It was compared with a text in ASCII only.
*   A mention is cut one unit late in both servers after the letter `İ`, which is two units of JavaScript in lower case and one as written. When that place falls inside a character of two units, such as in `İ@Ana𝒜`, the Node server sends two halves of the character and the Rust server sends U+FFFD twice.
*   The letters of a word, in `related` and `mentions`, are those of the Unicode that each program knows: a letter that only one of the two versions has is a letter in one server only. No such letter was compared.
*   **Half of a character.** JavaScript cuts a text at a number of UTF-16 units, which can leave half of a character such as an emoji: the first words of a page (`wordsOf`), the formula that KaTeX quotes in the message of an error, and an address of more than 10,000 units. Node keeps the half in JSON, and writes U+FFFD in its place when it sends HTML. A text in Rust holds no half, so the Rust server writes U+FFFD in both. `POST /api/preview` answers in JSON, so there the two servers differ for such a formula: `\ud83d` from Node, U+FFFD from Rust. 16 of the answers of `fixtures/markdown/` have one, and are kept with U+FFFD.
*   **The limits of the interpreter** are new ([the table](#the-limits-of-the-interpreter)). Node draws or checks whatever it is given, for as long as it takes, on the one thread that answers everyone.
*   **How deep a formula nests.** Each engine stops at the end of its own stack, and KaTeX then shows the formula as a wrong one. In Node the depth moves from one run to the next and with what ran before: on the machine of the measurements it drew from 625 to 1,149 square roots inside one another, from 1,938 to 2,950 braces and from 589 to 640 fractions. The interpreter drew 796, 3,822 and 682 each time. Other machines give other figures. So a formula between those depths is drawn by one server and shown as a wrong formula by the other. A formula of 5,000 fractions inside one another reaches the limit of 2 s first and is shown with "This formula is too large to draw.", where Node shows the error of its stack.
*   **`\message`, `\errmessage` and `\show` in a formula** write to the output of the Node server. The interpreter has no console, so the Rust server writes nothing, which is better.
*   **Characters newer than one of the two tables of Unicode.** Which characters are letters, marks, spaces and punctuation, and what the capital of a letter is, come from the tables of V8 in Node and from the tables of Rust and its crates here. They agree on every case that was compared. A character that only one of the two knows was not looked for.
*   **The punycode of a host whose label decodes to half of a character,** such as `xn--ww0c`: JavaScript keeps the half, and the Rust server writes U+FFFD.
*   `serde_json` and `JSON.parse` differ at the edges: a number such as `1e999`, half of a surrogate pair written as `\ud800`, and a body nested more than 128 levels deep are refused in Rust as not JSON.

The modules that speak to other servers add these. None changes an answer of the wiki that `pnpm compare` or a test found.

*   **What the other server sees.** The `fetch` of Node adds headers by itself: `accept-language`, `sec-fetch-mode`, `accept-encoding`, and `user-agent: node`, or `jose/v6.3.1` when it asks for the keys of an identity provider. The Rust server sends `user-agent: lonely-wiki` and `accept: */*` where a module names none, and asks for no compression. What a module names itself is the same in both: the signature of a webhook, the form and the secret that go to an identity provider, the headers that S3 signs.
*   **The size of an answer.** The Node server reads an answer whatever its size. The Rust server reads at most 32 MiB of Crossref, 64 MiB of a file of the bucket and of a model, and 1 MiB of an identity provider, and fails as for an answer that did not come. Of what the bucket says when it refuses a write, it reads 64 KiB. It reads nothing of the answer to a webhook, as the Node server.
*   **The time of the bucket.** `store.ts` sets no limit. The Rust server waits 300 seconds for a file.
*   **The certificates.** The Node server trusts the certificates of Node and those of `NODE_EXTRA_CA_CERTS`. The Rust server trusts the certificates of Mozilla that are compiled in, and no variable adds one: a provider, a model or a bucket with a certificate of a private authority is not reached over HTTPS yet.
*   **`FILES_URL` that is not an address.** The Node server does not start. The Rust server starts, says so in its first lines, and fails each time a file is kept or read. With `--files-to-storage` it ends with an error and the sentence `FILES_URL is not an address: the storage of files cannot be asked.`
*   **The words of some failures in the log,** which never leave the server: a body that is not JSON (the reader of each language says why in its own words, and an end that comes too soon has the words of Node in both), a connection that fails for another reason than refused, not found or too slow, and a token that `jose` refuses with a part of the token in the message, which the Rust server leaves out.
*   **A key of an identity provider.** Both refuse an RSA key under 2048 bits. The Rust server also refuses one over 8192 bits. It refuses a key that has a member `d` or `priv` whatever its value, where `jose` first looks at whether the value is empty: this was read in `jose`, not compared.
*   **A passage of the search by meaning that is cut inside a character of two units** (an emoji, at the cut) goes to the model with a lone half in Node and with U+FFFD in Rust. The database holds U+FFFD in both.
*   **Not compared:** `store` has no file in `tools/compare/requests/`. Its tests compare it with the Node code through `tests/node/`. `pnpm compare meaning` asks `GET /api/close` with a model that the file starts on this machine. The file of `oidc` runs with `OIDC_ROLE=reader` only, and the one of `sources` without `SOURCES`, so that nothing asks Crossref.

The email and the notices add these. The first is about a secret.

*   **`SMTP_URL` that is not `smtp://` or `smtps://`.** The Node server does not start, and the error that ends it holds the whole address, with its password: `nodemailer` takes the text for something else and fails with `Cannot create property 'mailer' on string '<the address>'`, which goes to the log. It was run with an address that starts with `http://` and with one that has no scheme. The Rust server starts, says in one line that it will send no email and why, without a letter of the address, and each message fails with the same sentence.
*   **An option of `SMTP_URL` that the Rust server does not know.** It reads `requireTLS`, `ignoreTLS`, `name`, `servername`, `authMethod` and `tls.rejectUnauthorized`, and leaves aside what the address already says (`secure`, `port`, `host`) and the pool. With any other option every message fails, and the sentence names the options that are known. `nodemailer` obeys many more, among them `sendmail`, `logger` and `debug`, which would run a program of the machine or write the conversation to the log, and ignores what it does not know. This was read in `nodemailer` 11.1.0, not run.
*   **How it signs in.** Both sign in only when the server says that it takes a sign-in, with `PLAIN` first and then `LOGIN`. `nodemailer` also speaks `CRAM-MD5`, and tries `PLAIN` when the server names only what it does not speak. The Rust server does neither: a server that offers neither `PLAIN` nor `LOGIN` gets the message without a sign-in, and most refuse it then. `nodemailer` says `HELO` to a server that refuses `EHLO`, and the Rust server fails. Neither was run.
*   **The words of a message that fails.** `mail_problem` of an access and the problem that the upkeep shows hold the words of the transport, which are not the same: for a certificate that nobody signed, `self-signed certificate; if the root CA is installed locally, try running Node.js with --use-system-ca` in Node, and `The connection to the server of email could not be made secure: ... invalid peer certificate: ...` in Rust. The Rust server starts each with the step that failed, and takes out of it the password in every form in which it travels. With `requireTLS=true` and a server that offers no `STARTTLS`, Node asks for it all the same and the Rust server does not: neither sends the message.
*   **The certificates of the server of email** are those of Mozilla that are compiled in, as for the other servers above. `tls.rejectUnauthorized=false` takes any certificate in both.
*   **The limits of time.** `nodemailer` waits 2 minutes to connect, 30 seconds for the greeting, and 10 minutes of silence at any moment after that. The Rust server waits 2 minutes and a half until the server was greeted, and 10 minutes for all the rest together.
*   **What the server of email sees.** The same sender, the same person, and the same headers in the same order. The `Message-ID` has the same form and other letters. The Rust server says `QUIT` before it hangs up, and Node hangs up. The text is the same when it is read, and how it travels (7bit, quoted-printable or base64, and where a long subject is cut) may differ for a text outside ASCII: `pnpm compare mail` compares the text as it is read, in English and in Portuguese.
*   **An email that is not ASCII, or that `lettre` does not take as an address.** The message fails in the Rust server with a sentence that says so. `nodemailer` writes the domain in Punycode and tries. This was read, not run.
*   **Compared:** the notices that a comment writes, by `pnpm compare comments`, which asks what each person was told after the comments that name people. The notices that changes write are compared too: `pnpm compare wiki` has people who follow the wiki, a folder and a closed folder from its first request, and asks what each was told at the end. `pnpm compare stories` asks for a page that the file itself put in the folder of data of both servers, and `pnpm compare story` for pages that each server builds.

The mirror in git adds these. The commits are the same, and so is every command of git.

*   **The words of a failure of the disk.** When a folder cannot be made or a file cannot be written or removed, the problem of the mirror has the words of Node in one server, such as `EEXIST: file already exists, mkdir '...'`, and `The mirror in ... could not make the folder ...: File exists (os error 17)` in the other. What git says is the same in both, and so are the sentences of the mirror itself. Found by `node tools/compare/mirror.mjs`.
*   **A command of git that does not end when asked.** Both ask a command that passed 60 seconds to end with SIGTERM. The Node server then waits for it without a limit, and every copy after it waits too. The Rust server kills it after 5 seconds. On Windows, where there is no SIGTERM, the Rust server kills at once, which is what Node does there. The first was run, the second was not.
*   **The limit of what git says** is 64 MiB of bytes in Rust. Node counts the units of the text as JavaScript holds it, so the two limits are the same for ASCII and not for a text outside it. Not compared: git says a few lines.
*   **`WIKI_MIRROR` that is set and empty** is no mirror in both. The Rust configuration keeps the empty path, and `mirror.rs` leaves it aside.
*   **A program that cannot be started for another reason than absent or forbidden** is named with the words of Rust after `spawn git`, where Node writes a code such as `EMFILE`. Not run.
*   **The same in both, and ported as it is.** The mirror trusts what the database holds. Three things that the wiki accepts stop it, and then no change is copied until someone repairs the folder by hand: a message of a change that holds the cut line of git, `# ------------------------ >8 ------------------------`, after which git reads no `Wiki-Revision:` in that commit; an approval by a person whose name has a new line followed by `Wiki-Revision:`; and a document whose path is under the path of another, such as `a.md/b.md` beside `a.md`, which a disk cannot hold. Each was run with `mirror.ts` first, and `tests/mirror.rs` and `node tools/compare/mirror.mjs` hold the three.
*   **Two protections, the same in both.** `wiki` refuses a path that climbs or that starts with a dot. The mirror checks again before it writes: a row with a part `..` or `.git`, which could only come from outside `wiki`, stops the copy with "The mirror does not write ...", and nothing is written outside the folder or inside the repository. Git gets the environment of the server without `DATABASE_URL`, `SMTP_URL`, `FILES_SECRET`, `OIDC_CLIENT_SECRET` and `EMBEDDINGS_KEY`, which a hook or a helper of git has no use for, and without `GIT_DIR`, `GIT_WORK_TREE` and the other variables that name another repository. `tests/mirror.rs`, the tests beside `mirror.rs` and `files.test.ts` hold both.
*   **Compared:** what `GET /api/upkeep` says of a mirror that fails, by `pnpm compare shell-installed`, which gives both servers a folder of git that holds somebody else's commits. **Not compared:** two servers that start with `--example`, since the Node one keeps the example in a PGlite: `fill` is compared by its rows, in `tests/example.rs`, and `tests/main.rs` starts the Rust server with the flag.

Writing together adds these. `node tools/compare/together.mjs` shows each one, and the first two are about safety.

*   **A number of 148 bytes stops the Node server.** A cursor whose client or clock is written as 147 bytes `0x80` and one `0x01` is read by `lib0` as Infinity, and `writeVarUint(Infinity)` never returns: the Node server answers nobody after it. Anyone who may write one document can send it. Run with `--hang`: `/health` gave no answer in a second, and the process was killed. With `lib0` alone, the memory of the process passed 2 GB in five seconds. The Rust server closes that connection with 4400, and a test holds it.
*   **What is written after the wiki told a connection to leave.** The Node server closes a connection that shows a cursor under another name, or whose person may no longer write the document, and goes on taking what that connection writes until it answers the close or 30 seconds pass. The others in the session received such an update. The Rust server takes nothing more from a connection that it told to leave.
*   **A save while an update waits for another** is 409 in the Rust server, with the words of a save whose last words did not arrive, and 200 in the Node server, which saves the text without those words. A browser never sends such an update. A connection that sends one whose beginning never comes keeps the others of that session from saving until the session ends.
*   **A browser that joins while an update waits** is given the document without it by the Rust server, and with it by the Node server. It gets those words when they go in. Both end with the same text.
*   **Nobody signed in.** The guard of the Rust server stands before every address under `/api/`, so a connection with no token is answered `401` with the JSON of `Sign in first.` The Node server answers with a status and no words: 403 from another site, 401 from the wiki's own screens, and 500 for a cookie that `decodeURIComponent` refuses. Someone who is signed in is refused by both in the same words, `HTTP/1.1 403 Refused`. It closes when `auth::OPEN` names `GET /api/together`.
*   **A WebSocket asked of another address** is cut by the Node server, and answered by the Rust server as any request to that address.
*   **A cursor nested more than 128 deep** closes the connection with 4400 in the Rust server. The Node server sends it on, a million deep too. The cursor of the editor is four deep.
*   **A message that is too long.** Both close with 1009. The Node server closes when the browser answers, and the Rust server a second after it said why, without reading the rest.
*   **A connection that does not read.** The Rust server keeps at most 64 MiB waiting for a connection, and then drops it. The Node server keeps what waits without a limit, as its code reads. This was not run against Node.
*   **The server's own save.** `together.ts` tells a session that someone published outside while it is not itself saving. Read in the code: a change of the session's own save whose notice arrives after the save ended would be told as one from outside. The Rust server remembers the changes that a session saved, and never tells them. It was not seen to happen in Node.
*   **Not compared:** a session whose document is deleted or closed while people write, and the times of the timers, which the tests of each server hold with a clock of their own.

The documents add these.

*   **The order of the links of `GET /api/graph`.** The statement names none, so PostgreSQL gives the links in the order of its own pages. Two databases with the same documents gave two orders, in one run of `pnpm compare wiki` of the three that compared the graph as it came. One server may do the same from one day to another, which was not seen. The request files compare the graph with its links in order. The Node server has the same statement.
*   **The warnings of a change that stops more than one story of one drawing.** The Node server checks the stories side by side and adds each warning when its story ends, so their order is the order in which the builds ended. The Rust server builds them side by side too and adds the warnings in the order of the stories. Read in the code, not run: it needs two stories that draw one document and a change that stops both.
*   **A list of changes with a change that has no edit.** `wiki.ts` would fail on it, and the Rust server shows no path for it. No address writes such a change, so neither was run.
*   **When the rules of folders are read.** The Node server reads what is closed to a person on every request to `/api`, `/render` and `/raw`. The Rust server reads it when a handler asks for the view. An address that needs no view asks the database once less, and answers the same.
*   **Not compared:** `store` has no file in `tools/compare/requests/`, since it needs a bucket: `tests/store.rs` runs the five tests of `store.test.ts` against a bucket on the machine of the test. An export is compared by what it holds, each entry with the fingerprint of its bytes, and not byte for byte ([above](#where-the-two-servers-differ-today)).

The highlights, the comments and the public pages add these.

*   **The day of a public page.** The line under the title says the day a document was created and the day it was last edited. `public.ts` writes the day in the time zone of the machine, and the Rust server writes the day of UTC, with the names of the months as Node 26 writes them for `en-US` and `pt-BR`. The two are the same in a container, whose clock is in UTC. `pnpm compare public` starts both servers with `TZ=UTC`, and `fixtures/server/public.json` holds 625 days.
*   **An `Accept-Language` with a byte outside ASCII.** The Rust server reads no header that has one, so such a header that starts with `pt` gives a page in Portuguese from Node and in English from Rust. Run with `pté` and with `pt-BR, é`. A browser sends this header in ASCII. The rule is in `auth::header`, which `web` calls.
*   **The same in both, and ported as it is.** In the text of a page, `&constructor;` becomes `function Object() { [native code] }`, since `highlights.ts` looks the name of an entity up in a plain object: a passage that a person selects over those words is not found. A person whose name holds `{when}` gets the day inside the name on a public page, and the sentence keeps its own `{when}`, since the two places are filled one after the other. A text with the character U+0000 (a note, the text of a comment, a path) is an error 500, which is PostgreSQL refusing it, and so are `/w/Home.md%00` and an address with a wrong escape, such as `/w/%ZZ`, for any visitor of a public wiki. An answer to a comment whose number is past what PostgreSQL holds as an integer is an error 500 too. Each was run in both.
*   **Compared:** what `/api/upkeep` shows of the open conversations, by `pnpm compare shell`, and the tools `upkeep` and `highlighted` of `/mcp`, by `pnpm compare mcp`. **Not compared:** the email and the webhook that a comment sends, which are in `tests/mail.rs` and `tests/webhooks.rs`, and in no request file. `pnpm compare public` reads the built `apps/web/dist/index.html`, and builds the screens when it is absent.

The layer for agents adds these.

*   **A body nested more than 128 deep** is refused by the Rust server with 400, as a body that is not JSON. The Node server reads it: a `ping` whose parameters are nested 100,000 deep was answered. Run with 128, 1,000, 5,000 and 100,000. A call of a tool is four deep.
*   **Half a character.** An escape such as `\ud83d` with no second half is no character. The Rust server reads it as U+FFFD, and the Node server keeps it and writes it back as the same escape: in an `id`, in the path that an error repeats, and in the call that is kept. The same holds for a `since` that is not a moment and whose first 40 units end inside a character. Each was run. No client writes such a text.
*   **A moment with no zone.** `since: "2026-12-24T18:00:00"` is read by Node in the time zone of the machine, and by the Rust server as UTC. The two are the same in a container, whose clock is in UTC. Run with both servers in `Pacific/Kiritimati`, and a moment one hour ahead of UTC: the Node server listed the change that was just published, and the Rust server listed none. The description of the tool asks for a moment with a zone.
*   **A call that cannot be kept.** When the row of a call cannot be written, the Node server answers the tool with the words of the database, such as `relation "tool_calls" does not exist`, and when the database is gone, with the words of its client. The Rust server answers `The wiki failed to answer. The error is in its log.`, since the words of the database go to the log and to no answer. Run with the table renamed.
*   **The same in both, and ported as it is.** The token of any principal opens `/mcp`: an editor or an owner as well as an agent, and the token of a person's session as well as one that the owner gave, though the refusal asks for the token of an agent. A request that holds a call and the notification that cancels it is never answered, and the connection stays open until the client leaves, while the tool runs and is kept. A call of a tool that does not exist, or with wrong arguments, is not kept. A tool named as something that every object of JavaScript has, such as `constructor`, answers `Tool constructor disabled` and not `not found`. An `id` written twice in a batch has one answer. A GET opens a stream that says nothing but its sign of life every 15 seconds, for as long as the client stays, and a token may open as many as it likes. A number of a revision, of a change or of a comment past what PostgreSQL holds as an integer answers `The wiki failed to answer. The error is in its log.`
*   **Not compared:** a request whose `Content-Length` is not a number, or that names two. The server of HTTP of each side answers it before the module sees it, as the code reads: it was not run. What the client of the SDK and Claude Code got was read from the Rust server alone ([the layer for agents](#how-the-two-were-shown-to-answer-the-same)).

The favorites, the readings and the settings add these.

*   **An outside address of the menu whose host has a label that starts with `xn--` and is not Punycode,** such as `https://xn--a.com/`. Node 26.13.1 keeps the address as it is written. The `url` crate refuses it, since the label does not decode to a name that a host may have, so the Rust server answers 400 with `... is not an address.` Found by `pnpm compare settings`. Then 61,575 addresses with hostile hosts, ports, paths and users were given to a copy of `outside` of `settings.ts` and to its port: the 8,280 that the two read differently all have such a label, and a label that is Punycode is read the same by both. A link that the Node server kept is shown by the Rust server as it is kept, as its code reads. The request file has no such host.
*   **A number of the logo that the wiki does not write.** The table keeps the number of the document as text. `settings.ts` reads it with `Number()`, and the Rust server as a whole number of 32 bits: a text such as `1e1` or `12.5`, which only a hand in the database writes, is a logo in one server and none in the other. Read in the code, not run.
*   **Compared:** what `/api/me`, `/api/sign-in`, `/api/document` and `/api/upkeep` show of these modules, by `pnpm compare shell`. The request files of the three modules also compare the rows: `tools/compare/kept.mjs` reads the tables `reads` and `settings` of the server that was asked, for the count of each document, and the name, the logo and the menu as they are kept. The bytes and the `ETag` of the logo are compared by their fingerprint. A count after half an hour, after thirty days and after four hundred needs a clock that moves, and is in `tests/reads.rs` only.

The addresses of `shell` and the start of the program add these. `pnpm compare shell`, `shell-installed` and `routes` found no difference in an answer: 950, 69 and the requests of every address of `app.ts`.

*   **Where the example is kept.** With `--example` the Node server keeps the wiki in a PGlite inside `data/example/db` and does not read `DATABASE_URL`. The Rust server fills the database of `DATABASE_URL` ([the flags](#the-flags)). The documents, the proposal and the lines that the server prints are the same.
*   **A `PORT` that is not a port,** such as `abc`, `70000` or `-1`. The Node server ends with the error of Node and its stack. The Rust server ends with one sentence that names the value. Both end with 1.
*   **`--files-to-storage` with no bucket named.** Both end with 1 and say `The wiki has no storage of files. Set FILES_URL, FILES_KEY_ID and FILES_SECRET.` The Node server prints the error with its stack, and the Rust server the sentence alone.
*   **The folder of the screens.** The Node server sends the screens from `apps/web/dist` beside its own file. The Rust server reads `WIKI_WEB`, or `apps/web/dist` in the folder where it was started ([build, run and test](#build-run-and-test)).
*   **The same in both, and ported as it is.** `GET /api/upkeep` shows every person and agent who signed in why the mirror, the search by meaning and the email fail, in the words of the failure: the folder of the mirror on the disk of the server, and the host and the port of the model. Its list of what is linked and not written names a target inside a closed folder to someone who does not read that folder, as a page that nobody wrote. `GET /api/sign-in` gives the name and the logo of a wiki that is not public to anyone, which is what the page of the sign-in shows. When the port is taken at the first start, the owner is made and the address to sign in is never printed. A path with `%00` is an error 500. Each was run in both.
*   **A request that is refused before its body is read, while the client still writes it.** The guard answers 401 or 403, the limit 400, and an address that does not exist 404, without reading the body, and the connection is closed. A client that is still writing a large body then fails to write, in both servers. Run on 2026-12-24 over a real connection, 20 times for each of seven requests with a body of 2 to 25 MiB, `POST /mcp` with no token among them: the write broke every time but once in the Node server and every time in the Rust server, and the client that went on to read got the refusal every time from both. `mcp.rs` reads the rest of a body that the transport refuses for its headers, since the SDK of the Node server reads it there. Nothing else does, as in the Node server.
*   **Not compared:** the lines of the start and the codes of the end are not in `pnpm compare`. They were compared by hand on 2026-12-24, for a first start, a second one, `--sign-in`, `--new-owner-address`, `--example --sign-in` and a port that is taken, and `tests/main.rs` holds what the Rust server prints.
