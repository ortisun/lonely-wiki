# The server in Rust

The server of the wiki is being written again in Rust ([decision 12](decisions/0012-the-server-is-written-in-rust.md)). This page says what is built, how to build, run and test it, which crates it uses, and how the rest is ported. It is the page to read for the state of the work.

**The Node server still runs the wiki.** `pnpm start`, `pnpm example`, the installation of [Put the wiki online](online.md) and every other page of `docs/` describe the Node server in `apps/server`. Nothing of it changes until the Rust server passes the same tests.

## What is built

Two stages: the foundation that every other module stands on, and the pages.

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
| `markdown/` | `markdown.ts`, and markdown-it with its plugins | The text of a page as HTML, its headings, its first words and its diagrams ([the pages](#the-pages)) |
| `mermaid.rs` | `mermaid.ts` | What is wrong with a Mermaid diagram |
| `engine/` | Nothing: Node ran the libraries itself | The interpreter of JavaScript that colors code, draws formulas and checks a diagram ([decision 13](decisions/0013-three-libraries-run-in-an-interpreter-inside-the-server.md)) |

Started, the Rust server answers `/health`, signs people in with a token, a password and a second factor, keeps accounts, gives and takes access, and keeps groups and the rules of folders. It sends the files of the built screens. **The screens do not work with it yet**: they ask `/api/me` first, and that address is ported last, with the others that join several modules.

It also draws a page: `markdown::render_page`, `words_of` and `mermaid_of` answer what `renderPage`, `wordsOf` and `mermaidOf` answer, and `mermaid::mermaid_problem` what `mermaidProblem` answers. **No address calls them yet**: the documents (`wiki`) and the view of who asks (`view`) come first, so the program `lonely-wiki` does not hold them until then.

Every other module has its file already, with a comment that names the TypeScript file, the addresses it owns, what it needs and its tests. Its `routes()` returns no address. [The modules](#the-modules) lists them.

## Build, run and test

Rust 1.100.0, which `rust-toolchain.toml` names, and a PostgreSQL: the installation uses 18, and the tests run on 17. Docker for the tests, unless you have a PostgreSQL of your own for them.

```bash
pnpm install && pnpm bundles          # the scripts of the interpreter, in packages/engine/dist
cargo build --release                 # target/release/lonely-wiki
DATABASE_URL=postgres://wiki:password@localhost:5432/wiki cargo run -p lonely-wiki-server
```

`pnpm bundles` builds the three scripts that the interpreter runs. They are not in git, and `cargo` packs them into the program. Without them the build stops and says: "The scripts of the interpreter are not built (packages/engine/dist/hljs.js is missing). Run `pnpm install` and `pnpm bundles` at the root of the repository, then build again." `pnpm check`, `pnpm check:rust` and `pnpm compare` run it first. A build also needs a C compiler, for the interpreter.

The server reads the same variables as the Node one ([the table](../README.md#start-on-your-machine)), with three differences:

*   **`DATABASE_URL` is required.** PGlite is gone. A database that the Node server made opens with the Rust one, and the reverse: the migrations are the same statements with the same numbers.
*   **`WIKI_DATA` and the screens are found from the folder where the server is started.** The Node server finds the root of the repository from its own file. A compiled program has no such file, so `data` and `apps/web/dist` are looked for in the current folder. Start it at the root of the repository, or name the folders.
*   **`WIKI_WEB` is new.** It names the folder of the built screens, for a server that does not run from the repository.

The flags are those of `main.ts`. `--sign-in` and `--new-owner-address` work. `--example` and `--files-to-storage` need modules that are not ported: the server says so and ends with an error.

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

Five things keep the two servers the same while both exist:

*   **`fixtures/core/`** holds the cases that both languages must agree on. `crates/core/tests/fixtures.rs` and `packages/core/test/fixtures.test.ts` read the same files, so `packages/core` and `crates/core` cannot come apart without a test failing.
*   **`crates/server/tests/migrations.rs`** reads `apps/server/src/db.ts` and fails when the list of migrations in Rust is not the same statements in the same order.
*   **`fixtures/markdown/`** holds what the Node server answers for 6,605 pages, and for the libraries that read an address in a text. `apps/server/test/pages-fixtures.test.ts` reads the pages in TypeScript, and `crates/server/tests/markdown.rs` and the tests beside `markdown/linkify.rs`, `mdurl.rs`, `punycode.rs` and `unicode.rs` ask the Rust server the same. [The pages](#the-pages) says what is in them.
*   **`fixtures/engine/`** holds what highlight.js, KaTeX and Mermaid answer in Node for 6,985 inputs. `tests/engine.rs` and `tests/mermaid.rs` ask the interpreter the same.
*   **`pnpm compare`** starts both servers, each on a new database, sends them the requests of `tools/compare/requests/`, and prints every answer that differs: the status, the body, the headers that matter and the cookies. It is not part of `pnpm check`.

## The crates

Only permissive licenses. `cargo deny check licenses` runs in `pnpm check` with `deny.toml`, which allows MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, Zlib, Unicode-3.0 and CDLA-Permissive-2.0, and nothing with a copyleft. No crate under MPL-2.0 is in the tree.

| Crate | License | Used by | Why |
|---|---|---|---|
| `axum` 0.8 | MIT | server | The addresses and the middleware, on `tokio` and `hyper`. Without its default features: only HTTP/1, the query and the `tokio` listener |
| `tokio` 1 | MIT | server | The runtime: the network, the timers, the signals, and the threads where a fingerprint is computed |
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
| `flate2` 1 | MIT or Apache-2.0 | core, server | Inflates the compressed diagram of a draw.io file, with its backend in Rust. In the server, packs the scripts of the interpreter at the build and unpacks one when its library is first used: 3.10 MB of scripts are 1.04 MB in the program |
| `rquickjs` 0.15.0 | MIT; it carries QuickJS-NG, MIT | server | The interpreter of JavaScript of `engine/`. It gave the same bytes as Node for the three libraries, stops a call at a limit of time or memory, and goes on afterward ([decision 13](decisions/0013-three-libraries-run-in-an-interpreter-inside-the-server.md)) |
| `entities` 1.0.1 | MIT | server | The table of the names of HTML entities, `&amp;` and 2,124 more, for the Markdown |
| `tower` 0.5, `http-body-util` 0.1 | MIT | the tests of the server | Call the application without a socket, and read a body |

The scripts of the interpreter are built from npm packages that the screens and the Node server already use, so `pnpm-lock.yaml` resolves nothing new. `packages/engine` pins them, and its build refuses a package whose license `deny.toml` does not allow:

| Package | License | What the interpreter does with it |
|---|---|---|
| `highlight.js` 11.13.0 | BSD-3-Clause | Colors a block of code: `highlight.js/lib/common`, as `markdown.ts` |
| `katex` 0.19.1 | MIT | Draws a formula |
| `@vscode/markdown-it-katex` 1.1.2 | MIT | Its two renderers write the HTML around a formula, and the formula in the color of an error |
| `mermaid` 13.0.0 | MIT | Reads a diagram. It brings 37 packages into its script |
| `rolldown` 1.5.0 | MIT | Builds each script. It is the bundler that the screens are built with, and is not in a script |

The notices of the licenses of the 41 packages inside the scripts are at the top of each script, so inside the program, and in `packages/engine/dist/NOTICES.txt`.

Later stages add, each with the module that needs it: `yrs` for writing together, `lettre` for email, `jsonwebtoken` and `reqwest` with rustls for the identity provider and the requests to other servers. None is a dependency today.

Three choices have a reason that is not in the table:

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
*   **The interpreter is a `Part` of the state:** `state.part::<Engine>()`. One line of `lib.rs` declares the module, since it belongs to no TypeScript file.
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

The program `lonely-wiki` built for release is 4,438,032 bytes on `develop` and 4,438,096 bytes with these modules, since nothing that it starts calls them yet. With a call to `render_page` and to `mermaid_problem` added to it for the measurement, it is 7,157,536 bytes: 2.7 MB more, of which 1.04 MB are the three scripts.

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
*   **The answer.** `reply::json`, `reply::text` and `reply::html`. JSON is written as `JSON.stringify` writes it, so `1.0` is `1`.

### SQL

The statements are copied from the TypeScript. `Db` and a transaction both have `query`, `first`, `one`, `execute` and `json`, from the trait `Queries`, so a function that takes `&impl Queries` runs inside a transaction or outside one.

*   **A transaction** is `let tx = db.begin().await?;`, the statements on `tx`, then `tx.commit().await?`. A transaction that is dropped without a commit is rolled back, so `?` in the middle is safe.
*   **The type of a parameter** is the one PostgreSQL expects: `i32` for `int`, `&[i32]` for `int[]`, `&str` for `text`, `db::Moment` for `timestamptz`, `db::Day` for `date`. A wrong type is an error when the statement runs, not when it compiles, so every statement needs a test that runs it. A number of a body is an `i64`: `db::int` and `db::ints` make it an `i32`, or the error that PostgreSQL gives the Node server.
*   **A row as JSON.** `json` and `row_to_json` give a row as `pg` of Node gives it: an `int` as a number, a `bigint` as text, a `timestamptz` as the ISO text with milliseconds. Use them where the TypeScript sends rows as they come.
*   **A migration** is added to `db.ts` and to `migrations.rs`, the same statement in both. A published one is never edited.

### What one module tells the others

When a change is published, proposed or decided, `wiki` calls `events::changed`. A new comment calls `events::commented`. These call the functions that `notices`, `mail`, `webhooks`, `together`, `mirror`, `meaning`, `stories`, `store` and `public` have in their files already, empty, with the signature they keep. A module is ported by filling its function, and whoever calls the event does not change.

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
*   A test that needs a module that is not built is left out and listed in [the tests that wait](#the-tests-that-wait). Whoever ports that module adds it.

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
| `main.ts`, without two flags | `main.rs` | Started by `pnpm compare` |
| `markdown.ts`, without its address | `markdown/` | `tests/markdown.rs`, and beside the code of the four files that read an address |
| `mermaid.ts` | `mermaid.rs`, `engine/` | `tests/mermaid.rs`, `tests/engine.rs` |

**Group A, first: needs only the foundation**

| TypeScript | Rust | What it needs | Its tests |
|---|---|---|---|
| `merge.ts` | `merge.rs` | A crate that compares lines as the package `diff` does | The merges of `wiki.test.ts` |
| `related.ts` | `related.rs` | Nothing | `related.test.ts` |
| `stories.ts` | `stories.rs` | Nothing: it runs the command line of lonely-chart | The stories of `wiki.test.ts`, `view.test.ts` and `http.test.ts` |
| `store.ts` | `store.rs` | `reqwest` with rustls; the signature of S3 with `hmac` and `sha2` | `store.test.ts` |
| `files.ts` | `files.rs` | A crate that writes a zip | `files.test.ts` |
| `mentions.ts` | `mentions.rs` | Nothing | The mentions of `notices.test.ts` |
| `guides.ts` | `guides.rs` | Only `crates/core` | The guides of `kit.test.ts` |
| `sources.ts` | `sources.rs` | `reqwest` with rustls | `sources.test.ts` |
| `oidc.ts` | `oidc.rs` | `jsonwebtoken`, `reqwest` with rustls. `Principals::sign_in` is built | `oidc.test.ts` |
| `meaning.ts` | `meaning.rs` | `reqwest` with rustls | `meaning.test.ts` |
| `webhooks.ts` | `webhooks.rs` | `reqwest` with rustls | `webhooks.test.ts`, and the webhooks of `accounts.test.ts` |

Five of these, and `markdown`, own an address that reads documents through a view: `POST /api/preview`, `POST /api/related`, `GET` and `POST /api/story`, `GET /render/{hash}`, `GET /api/close` and `GET /api/export`. The rules of the module are ported in group A, and the address is added to the same file in group D, when `view` exists.

**Group B: needs group A**

| TypeScript | Rust | What it needs | Its tests |
|---|---|---|---|
| `wiki.ts` | `wiki.rs` | `markdown`, `merge`, `mermaid`, `related`, `store`, `stories`, `files` | `wiki.test.ts` |
| `notices.ts` | `notices.rs` | `mentions` | `notices.test.ts`, and the following of `accounts.test.ts` |

**Group C: needs `wiki` or `notices`**

| TypeScript | Rust | What it needs | Its tests |
|---|---|---|---|
| `view.ts` | `view.rs` | `wiki`. It gives every later module the view of who asks, `c.get("view")` of the TypeScript | `view.test.ts`, most of `http.test.ts`, and the closed folders of `groups.test.ts` |
| `mail.ts` | `mail.rs` | `notices`, and `lettre` | The email of `accounts.test.ts`, `notices.test.ts` and `second-factor.test.ts` |
| `mirror.ts` | `mirror.rs` | `wiki`, `files` | The mirror of `files.test.ts` |
| `example.ts` | `example.rs` | `wiki`, and the flag `--example` | The example of `kit.test.ts` and `http.test.ts` |

**Group D: needs `view`**

| TypeScript | Rust | What it needs | Its tests |
|---|---|---|---|
| `favorites.ts` | `favorites.rs` | `view` | The favorites of `own.test.ts` |
| `reads.ts` | `reads.rs` | `view` | `reading.test.ts` |
| `settings.ts` | `settings.rs` | `view` | The name, the logo and the menu of `own.test.ts` |
| `highlights.ts` | `highlights.rs` | `view`, `markdown` | `highlights.test.ts` |
| `together.ts` | `together.rs` | `view`, `wiki`, and `yrs`. WebSocket in `axum` | `together.test.ts` |
| The six addresses of group A | The same files | `view` | With the tests of each |

**Group E: needs group D**

| TypeScript | Rust | What it needs | Its tests |
|---|---|---|---|
| `comments.ts` | `comments.rs` | `view`, `highlights`, `markdown`, `mentions` | `comments.test.ts`, and the comments of `http.test.ts` |
| `public.ts` | `public.rs` | `view`, `wiki`, `markdown`, `settings` | `public.test.ts` |

**Group F: needs group E**

| TypeScript | Rust | What it needs | Its tests |
|---|---|---|---|
| `mcp.ts` | `mcp.rs` | `view`, `wiki`, `comments`, `highlights`, `settings`, `meaning`, `guides` | The tools of `http.test.ts` and `kit.test.ts` |

**Last**

| TypeScript | Rust | What it needs | Its tests |
|---|---|---|---|
| The addresses of `app.ts` that join several modules: `GET /api/me`, `GET /api/sign-in`, `GET /api/document`, `GET /api/upkeep` | `shell.rs` | Everything | What is left of `accounts.test.ts`, `own.test.ts`, `second-factor.test.ts` and `http.test.ts` |
| `main.ts`: `--example` and `--files-to-storage` | `main.rs` | `example`, `wiki`, `store` | By hand |

Then the Node server is removed, with the fixtures test of `packages/core` kept for the screens, and this page, the architecture and the installation are written for one server.

### Open questions, decided when the module is reached

*   **Writing together.** The browser speaks the protocol of Yjs. `yrs` is the port of Yjs in Rust, and that the two understand each other for the documents of the wiki is to be shown by a test with a real browser.
*   **The example.** `pnpm example` keeps the example wiki in a PGlite of its own. With PostgreSQL only, it needs a database of its own.

Two questions that stood here are answered. The check of a Mermaid diagram, the formulas and the colors of code stay in the server, in an interpreter of JavaScript inside it ([decision 13](decisions/0013-three-libraries-run-in-an-interpreter-inside-the-server.md)).

## The tests that wait

The tests of the six TypeScript files that the foundation and the pages touch, and where each one is.

**`accounts.test.ts`** (15 tests). Ported: the two of "passwords", the five of "an account", "says that it sends no email when the installation named no server" for `POST /api/account/mail`, and "reads nothing until the owner opens the wiki, and nothing after it closes" asked of `/api/people` in the place of `/api/documents`. They wait:

| Test | Waits for |
|---|---|
| "follows, lists the notices, and counts them for the sidebar" | `notices`, `wiki`, `shell` |
| "says that it sends no email ...": the parts about `/api/me`, `/api/sign-in` and `/api/forgot` | `shell`, `mail` |
| "sends the address of a new person, and one for who forgot the password" | `mail` |
| "lets only the owner name an address, and shows its secret once" | `webhooks` |
| "gives a file as a download, never as a page of the wiki" | `wiki`, `view` |
| "reads what is published now, outside the closed folders, and only that" | `wiki`, `view`, `comments` |
| "gets the published story without sending one" | `stories`, `wiki` |

**`groups.test.ts`** (10 tests). Ported in full: "is made, renamed, given other members and removed by the owner only". Ported as far as the principals answer, with `Principals::hidden`, `limits` and `protected` in the place of the documents: "reads a closed folder through its members, and stops when someone leaves it", "follows the page when it moves", and "is refused for a page that the wiki does not have, and is one rule for each page". These three are ported again in full with `view`. They wait:

| Test | Waits for |
|---|---|
| "closes that page and no other, in every answer" | `wiki`, `view`, `notices`, `comments` |
| The five of "a folder that only some people change" | `wiki`, `view`, `mcp` |

**`own.test.ts`** (19 tests). None is ported: every one needs `settings`, `favorites` or `wiki`.

**`second-factor.test.ts`** (31 tests). Ported: 30. Where the TypeScript asks `/api/me`, the Rust test asks the principals the same question. Where it asks `/api/documents` or `/mcp` only to know that a ticket opens nothing, the Rust test asks `/api/people`. The two tests of the address for a forgotten password ask the principals for the address that `mail` would send. They wait:

| Test | Waits for |
|---|---|
| "is false for a visitor" | `shell` |
| The same 30 tests, with `/api/me`, `/mcp` and `/api/forgot` as the TypeScript asks them | `shell`, `mcp`, `mail` |

**`http.test.ts`** (22 tests). Ported in full: "asks for a session, and refuses a write from another site", asked of `/api/access` and `/api/visitors`, "does not let an agent's token open the screens", "never runs what a page writes", "draws links, embeds, missing targets and headings", and "colors code, draws formulas, numbers the notes and shows the tasks of a page", which is in `tests/markdown.rs` and, for the versions of the libraries, in `tests/engine.rs`. Two are ported as far as the pages and the check answer:

| Test | Ported | Waits for |
|---|---|---|
| "takes a Mermaid diagram of any kind, and says where a wrong one is wrong" | What `mermaid_problem` says of each diagram, in `tests/mermaid.rs` | `wiki`: the report of `wiki.check`, and the status 422 when a wrong diagram is saved |
| "draws a Mermaid diagram written in a page, and warns when it is wrong" | The HTML of the page and its diagrams, in `tests/markdown.rs` and `tests/mermaid.rs` | `wiki`: the warning "A Mermaid diagram of this page cannot be drawn." of `wiki.check` |

The other 15 wait for `wiki`, `view`, `stories`, `related`, `sources`, `highlights`, `guides`, `example` and `mcp`.

**`public.test.ts`** (20 tests). Ported in full, in `tests/markdown.rs`: the four of "the text of a page, for whoever runs no script". The other 16 wait for `public`.

`tests/http.rs` and `tests/accounts.rs` also test what no TypeScript test asks: the headers of every answer, the limit of a body, the answer to an address that does not exist, the files of the screens, the shape of `/api/access`, and the sign-in of an identity that a provider vouches for. `apps/server/test/pages-fixtures.test.ts` asks `markdown.ts` for every page of `fixtures/markdown/` again, so a change of the TypeScript that the fixtures do not have fails a test. `tests/markdown.rs`, `tests/engine.rs` and `tests/mermaid.rs` test what the TypeScript gets from Node: that the deepest page is read on half the stack of a thread of the server, that a call past a limit is stopped and the next one answered, and that many ask the interpreter at once.

The other 15 test files of `apps/server/test` belong to modules that are not built.

## Where the two servers differ today

Known, and small. Each is closed or accepted when the Rust server is whole.

*   A group asked with a member number too large for PostgreSQL is an error 500 in both. The Node server takes a number of a group before it fails, and the Rust one does not, so the next group has another number.
*   Hono looks for an address after `decodeURI`, which undoes every escape but those of the marks that divide an address. The Rust server undoes the escapes of letters, digits and plain marks before it looks, which is what finding an address needs, so `/api/%61ccess` is `/api/access` in both. An address with an escaped `%`, such as `%2561`, was not compared.
*   The QR code of the second factor is a valid code of the same address, but not the same pattern of modules: the two libraries do not draw it the same way.
*   A YAML error in the front matter has another text after `The front matter does not parse:`. Five tags of YAML, `!!binary`, `!!timestamp`, `!!set`, `!!omap` and `!!pairs`, are not read as the Node library reads them.
*   **Half of a character.** JavaScript cuts a text at a number of UTF-16 units, which can leave half of a character such as an emoji: the first words of a page (`wordsOf`), the formula that KaTeX quotes in the message of an error, and an address of more than 10,000 units. Node keeps the half in JSON, and writes U+FFFD in its place when it sends HTML. A text in Rust holds no half, so the Rust server writes U+FFFD in both. 16 of the answers of `fixtures/markdown/` have one, and are kept with U+FFFD.
*   **The limits of the interpreter** are new ([the table](#the-limits-of-the-interpreter)). Node draws or checks whatever it is given, for as long as it takes, on the one thread that answers everyone.
*   **How deep a formula nests.** Each engine stops at the end of its own stack, and KaTeX then shows the formula as a wrong one. In Node the depth moves from one run to the next and with what ran before: on the machine of the measurements it drew from 625 to 1,149 square roots inside one another, from 1,938 to 2,950 braces and from 589 to 640 fractions. The interpreter drew 796, 3,822 and 682 each time. Other machines give other figures. So a formula between those depths is drawn by one server and shown as a wrong formula by the other. A formula of 5,000 fractions inside one another reaches the limit of 2 s first and is shown with "This formula is too large to draw.", where Node shows the error of its stack.
*   **`\message`, `\errmessage` and `\show` in a formula** write to the output of the Node server. The interpreter has no console, so the Rust server writes nothing, which is better.
*   **Characters newer than one of the two tables of Unicode.** Which characters are letters, marks, spaces and punctuation, and what the capital of a letter is, come from the tables of V8 in Node and from the tables of Rust and its crates here. They agree on every case that was compared. A character that only one of the two knows was not looked for.
*   **The punycode of a host whose label decodes to half of a character,** such as `xn--ww0c`: JavaScript keeps the half, and the Rust server writes U+FFFD.
*   `serde_json` and `JSON.parse` differ at the edges: a number such as `1e999`, half of a surrogate pair written as `\ud800`, and a body nested more than 128 levels deep are refused in Rust as not JSON.
