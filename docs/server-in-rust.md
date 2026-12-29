# The server

The server of the wiki is one program, `wiki-pp`, written in Rust ([decision 12](decisions/0012-the-server-is-written-in-rust.md)), with a PostgreSQL beside it. Node builds the screens and the three scripts of the interpreter, and is not in the program. This page says what the server is, how to build, run and test it, which crates it uses, what it keeps in memory, what it costs, and its limits and known defects.

Until 2026-12-25 the wiki had a server written in Node, in `apps/server`. This server was written to answer as that one did, and took its place. [How it replaced the Node server](#how-it-replaced-the-node-server), at the end of the page, is the history of that: what was measured of both, what stayed, what changed for whoever ran the Node server, and how to go back.

| To know | Read |
|---|---|
| What each file holds | [What it is](#what-it-is) |
| How to start it, its flags, how it ends, how it is tested | [Build, run and test](#build-run-and-test) |
| What it depends on, and why | [The crates](#the-crates) |
| How a page becomes HTML, and the interpreter of JavaScript inside the server | [The pages](#the-pages) |
| The rules that a module follows | [How a module is written](#how-a-module-is-written) |
| What a change reads and writes | [What a publication writes](#what-a-publication-writes) |
| What a reading asks of the database, and what the server keeps in memory | [What a reading costs](#what-a-reading-costs) |
| The image, the installation, the example, and what it costs on Linux | [On Linux](#on-linux) |
| What is missing, wrong or slow | [Limits and known defects](#limits-and-known-defects) |

## What it is

Two crates. Every address that the screens and the agents ask is answered by `crates/server`.

*   **`crates/core`.** What a document says, by kind: `kinds`, `paths`, `links`, `extract`, `blocks`, `passages`, `review` and `suggest`, the rules that `packages/core` holds in TypeScript for the screens. It reads no file, no database and no network. It also holds what the rules need and JavaScript gave for free: `js` (how JavaScript compares, cuts and writes text, and writes JSON), `xml` (the reader of draw.io and BPMN) and `yaml` (the front matter of a page).
*   **`crates/server`.** Everything that touches the database, the network and the disk, and the program `wiki-pp`. The tables below say what each file holds.

Started, the server answers `/health`, signs people in with a token, a password, a second factor and an identity provider, keeps accounts, gives and takes access, keeps groups and the rules of folders, keeps the addresses of webhooks and tests one when asked, and asks Crossref for papers. It sends the files of the built screens. It keeps the documents: a person or an agent checks, publishes and proposes changes, a person approves, rejects and restores, and everyone reads the list, the history, the versions, the search, the graph, the stories and the export that their role, their groups and the rules of folders allow. A change that is published tells who follows, the email, the webhooks, the mirror, the search by meaning and the storage of files. It sends email when the installation names a server: the address of a new person, an address for who forgot the password, and, each minute, what gathered for who follows something. A text that is being written is drawn at `POST /api/preview`, a Mermaid diagram is checked before it is saved, and the page that a reader opens is drawn by `GET /api/document`. Several people write one text in a session, and agents reach the wiki at `/mcp`.

**The base,** which every module stands on.

| File of `crates/server/src` | What it holds |
|---|---|
| `config.rs` | What the installation says, from the same variables |
| `errors.rs` | One error type, with the status and the JSON of each kind |
| `db.rs`, `migrations.rs` | The pool, the transactions, the limit of time of a statement, the migrations, a row as JSON, and the stores of what the server keeps in memory ([what the server keeps in memory](#what-the-server-keeps-in-memory)) |
| `passwords.rs` | The fingerprint of a password, and the brake on guessing |
| `second_factor.rs` | The codes of an authenticator app, its address, the QR code and the recovery codes |
| `principals/mod.rs` | Who has access: tokens, sessions, tickets, roles, groups and the rules of folders |
| `principals/routes.rs` | Sign in and out, the account, the second factor, **Access**, visitors, groups and rules |
| `auth.rs` | Where a write comes from, who asks, and the cookies |
| `input.rs` | The shape of a body, with the same words when it is wrong |
| `app.rs`, `web.rs`, `reply.rs` | The headers, the limit of a body, `/health`, the files of the screens, and how an answer is written |
| `state.rs`, `events.rs` | What the handlers share, and what one module tells the others |
| `main.rs` | The program `wiki-pp` |
| `fetch.rs` | One way to ask another server: the time it may take, how much of the answer is read, and what happens when it sends the wiki elsewhere |

**The modules that ask another server,** each through `fetch.rs`.

| File of `crates/server/src` | What it holds |
|---|---|
| `webhooks.rs` | The addresses that the wiki tells when something happens, and `/api/webhooks` |
| `sources.rs` | The papers of Crossref, and `GET /api/sources` |
| `store.rs` | The bucket that keeps images and files, with the signature of S3 |
| `meaning.rs` | The search by meaning: the passages, the model, and what is close to a question, at `GET /api/close` |
| `iam.rs`, `oidc/grants.rs` | Identity profiles, the Firebase exchange and scope checks for a separate JWT authorization server. [Settings](sign-in.md#with-an-identity-provider) |
| `oidc.rs` | Sign-in with an identity provider, `GET /api/oidc/start` and `GET /api/oidc/callback` |

**The text of a page.**

| File of `crates/server/src` | What it holds |
|---|---|
| `markdown/` | The text of a page as HTML, its headings, its first words and its diagrams ([the pages](#the-pages)). `POST /api/preview` |
| `mermaid.rs` | What is wrong with a Mermaid diagram |
| `engine/` | The interpreter of JavaScript that colors code, draws formulas and checks a diagram ([decision 13](decisions/0013-three-libraries-run-in-an-interpreter-inside-the-server.md)) |

`markdown::render_page`, `words_of` and `mermaid_of` give the HTML of a page, its first words and its diagrams, and `mermaid::mermaid_problem` says what is wrong with a Mermaid diagram. Six things call them: `GET /api/document`, `POST /api/preview`, the check of a change, the comments, the highlights and the public pages.

**The modules that take a text and give a text.**

| File of `crates/server/src` | What it holds |
|---|---|
| `merge.rs` | Two edits of one text, joined, or refused when they meet. It compares the lines as the package `diff` does |
| `related.rs` | The words that carry the subject of a text, which the wiki searches for |
| `mentions.rs` | Who a comment names with `@`, and the marks around each name in its HTML. A name is found in the text in lower case and marked where it is written: the letter `İ` is longer in lower case, so each place is counted again in the text as written |
| `guides.rs`, `guides/texts.rs` | How each kind of document is written, with an example that the tests check. The texts are in `guides/texts.rs`, which people edit |
| `files.rs` | The bytes of a document, and every document in one zip |
| `stories.rs` | The command line of chart++: what it runs with, its limits of time and of output, and the pages it built |

Four of the six answer an address. `GET /render/{hash}` of `stories` sends the page of a story that was built, with the headers that give it an origin of its own. `POST /api/related` of `related`, `GET` and `POST /api/story` of `stories` and `GET /api/export` of `files` read documents through the view of who asks. The server also says at its start when it finds no command line of chart++.

**The notices and the email.** What they keep is their own tables, and what `wiki` tells them is small: which change, and whether it was proposed, published or refused.

| File of `crates/server/src` | What it holds |
|---|---|
| `notices.rs` | Who follows a document, a folder or the whole wiki, what each person is told when a change or a comment comes, and what was read. `GET /api/notices`, `POST /api/notices/read`, `GET /api/following` and `POST /api/follow` |
| `mail.rs` | The three messages of the wiki, in English and in Portuguese, the turn that sends what gathered, and a message that leaves over SMTP. `POST /api/forgot` |

**The documents.**

| File of `crates/server/src` | What it holds |
|---|---|
| `wiki/mod.rs` | The list, a document by its path or by a path that it had, the links, the history, a revision, the search, the documents close to a text, the graph, what the wiki lacks, and the story of a document with the drawings that it names |
| `wiki/changes.rs` | What an edit does and what stops it, a change that is published or proposed, a proposal that is approved over what changed meanwhile, rejected, a revision that is restored, the changes and one change as a reader may see them. It is the only code that writes a document |
| `view.rs` | `View`, which a handler takes as an argument: every reading without what the person may not read, and every writing with the rights of the person. `GET /api/documents`, `/api/history`, `/api/revisions/{id}`, `/api/search`, `/api/graph`, `/api/changes`, `/api/changes/{id}` and `/raw/{revision}`, and `POST /api/changes`, `/api/check`, `/api/revisions/{id}/restore`, `/api/changes/{id}/approve` and `/api/changes/{id}/reject` |

`wiki` calls `events::changed` and `events::published`, so a change tells the notices, the email, the webhooks, the mirror and the search by meaning. A new comment calls `events::commented`, which tells the notices, the email and the webhooks. `Wiki::mermaid_problems` in `wiki/changes.rs` is the one place where `wiki` meets the interpreter: it asks `mermaid` of a `.mmd` document, which is refused when it does not draw, and of each diagram that `markdown` finds in a page, which is saved with a warning.

**What each person keeps, and what the owner gives the wiki.** A person marks the documents to keep at the top of the sidebar, the wiki counts how many times a document was opened and never who opened it, and the owner gives the wiki its name, its logo and its menu.

| File of `crates/server/src` | What it holds |
|---|---|
| `favorites.rs` | The mark of one person on one document. `GET /api/favorites` and `POST /api/favorite` |
| `reads.rs` | A number for a document and a day. Who opened what in the last half hour is in memory only, so that a person counts once, and is never written. `POST /api/read` |
| `settings.rs` | The name, the logo and the menu: each value checked again when the owner saves, the logo sent only as a visitor would see it, and the menu without the links to what a reader does not read. `GET /logo`, and `GET` and `POST /api/settings` |

**The mirror and the example.** Neither answers an address.

| File of `crates/server/src` | What it holds |
|---|---|
| `mirror.rs` | With `WIKI_MIRROR`, each published change as a commit of git in a folder of its own, by its author, on its day, and a push with `WIKI_MIRROR_PUSH=1`. It runs the program `git`, never through a shell, with what a person wrote on the input of the command. `mirror::problem` is what `GET /api/upkeep` shows the owner |
| `example.rs` | The 15 files of `examples/payments`, kept in the program, and `fill`, which writes them into an empty wiki and leaves one proposal of an agent. The flag `--example` calls it ([the flags](#the-flags)) |

**What the mirror does with a message, a name and a path.** They reach the folder as the wiki holds them, but for four things. The last line of the message of a commit, `Wiki-Revision:` and a number, says which revision the folder holds. The mirror reads that line itself and does not ask git for it, since git reads no such line after its cut line, `# ------------------------ >8 ------------------------`: a message that holds the cut line, or a line that looks the same above the last one, does not stop the copy. The name of who approved a change is written on one line, `Approved-By:` and the name with a space where it has a new line, so a name cannot add a line of its own to a commit. The wiki holds a document under the path of another, such as `a.md/b.md` and `a.md`, and a disk holds a file or a folder at one name: the folder keeps the name, and the document `a.md` is the file `.a.md` beside it until no document is under `a.md/`, when it is `a.md` again. No path of the wiki has a part that starts with a dot, so `.a.md` is no other document. The author of a commit is the author of the change, by name. Git takes out of the two ends of a name its spaces and `. , : ; < > " \ '`, and makes no commit with a name of nothing else, so the commit of someone whose name is only that says `No name`. And a name of a path, between two `/`, has 250 bytes at most in the wiki, which refuses a longer one when a change is checked: a disk holds a name of 255 bytes, and the file beside a folder has one dot more. `tests/mirror.rs` holds the four, with a folder whose last commit was written before the mirror read the last line itself, and a document of the longest name beside a folder of that name.

**The modules that draw a page.** A person marks passages of a page, for that person alone. People and agents comment on a document and on a passage of it. And a public wiki gives each document to whoever runs no script: a search engine, a reader of feeds, a browser with scripts turned off.

| File of `crates/server/src` | What it holds |
|---|---|
| `highlights.rs` | The text of a page as a reader sees it, a passage in it, the highlights of one person with their notes, and the passages that several people marked, with a number and never a name. `GET` and `POST /api/highlights`, and `POST` and `DELETE /api/highlights/{id}` |
| `comments.rs` | The conversations of a document: a comment, its answers, the passage that the first one is about, who resolves and who removes. The text of a comment is drawn as a page is, with the people it names marked. `GET` and `POST /api/comments`, `POST /api/comments/{id}/resolve` and `DELETE /api/comments/{id}` |
| `public.rs` | The page of a document inside the page of the screens, with its title, its description, its address and its text, in English or in Portuguese, which `web` sends for `/` and `/w/...` of a public wiki. The two places of "Created by {who}, {when}" are filled in one reading of the sentence, so a name is written as it is, also one that holds `{when}`. `GET /robots.txt`, `/sitemap.xml` and `/feed.xml` |

A highlight is read, changed and removed only by the person who made it: `tests/highlights.rs` tries each address as another person, as the owner, as an agent, as a visitor of a public wiki and as a reader whose folder was closed. The text that a passage is found in is the HTML of the page without its marks, with the six names of HTML that a page of the wiki writes read as their characters (`&amp;`, `&lt;`, `&gt;`, `&quot;`, `&apos;` and `&nbsp;`) and the numbers such as `&#39;`. Any other name stays as it is written: `&copy;`, and `&constructor;` or `&toString;`, which name something that every object of JavaScript has and no character. Raw HTML in a comment stays text: `tests/comments.rs` writes 35 texts made to break out of a comment and reads each answer tag by tag: no tag and no attribute but those of the Markdown of the wiki. Every value that a person wrote and that `public` puts in HTML or XML outside the text of a page goes through `public::text`: the title, the path and each part of it, the name of the wiki, the name of who wrote, the words of a diagram and the message of a change. `tests/public.rs` writes `</title>`, `"><script>`, `</script>`, U+2028 and a control character in a title, a path, the name of an agent and the message of a change, and the marks of HTML in the name of the wiki, which the settings keep without such characters, and looks at each place.

**Writing together,** built on `view` and `wiki` ([writing together](#writing-together)).

| File of `crates/server/src` | What it holds |
|---|---|
| `together/mod.rs` | The sessions: who may open one, the WebSocket at `GET /api/together`, what a connection may send and show, the save under the name of who saves, a version from outside joined to the text, and the timers, on the clock of the state |
| `together/text.rs` | The text of a session as a document of `yrs`: the seed of a revision, what a browser lacks, an update that is taken, and the text rewritten to another version |
| `together/awareness.rs` | The cursors: which state is newer, who is told, and a cursor that nobody renewed for 30 seconds |
| `together/wire.rs` | The numbers and the frames of the wire, read as `lib0` reads them |
| `together/json.rs` | A state read and written again as JavaScript does it, so that a cursor reaches a browser in the bytes that another browser wrote |

**The layer for agents,** built on every module that a tool asks ([the layer for agents](#the-layer-for-agents)).

| File of `crates/server/src` | What it holds |
|---|---|
| `mcp.rs` | Who may ask, and the transport: the headers that a POST needs, the limit of a body, a batch, the answer as JSON, the stream of a GET, and each refusal with its status and its words |
| `mcp/protocol.rs` | The messages of the protocol, the result of `initialize`, the errors of a method, and the order in which a batch is answered |
| `mcp/tools.rs` | The list for a role, each tool over the view of the agent, what an error of the wiki becomes, and the call that is kept |
| `mcp/zod.rs` | One description of what a tool takes, which gives the JSON Schema of the list, the words of a refusal, and the arguments as the tool gets them |
| `mcp/json.rs` | A body read as JavaScript reads it: the numbers, the order of the keys, a key written twice |
| `mcp/moment.rs` | The moment of `since` in `recent_changes` |

**The addresses that join several modules.** Each asks the modules above what they know and writes one answer. None reads a document around `view`: what a person may not read is left out by the same code as everywhere else.

| File of `crates/server/src` | What it holds |
|---|---|
| `shell.rs` | Who asks and what they may do, with the name, the logo and the menu of the wiki, the notices not read and what the installation offers. What the page of the sign-in needs before anyone signed in. A document with its page drawn, its links, who follows it, how often it was opened and what the person may do with it. And what the wiki asks to be looked after |

The screens ask `/api/sign-in` and `/api/me` first and read a page at `/api/document`. `Reads::of` and `Reads::summary` are shown by `/api/document` and `/api/upkeep`, `Settings::brand` and `Settings::shown` by `/api/sign-in` and `/api/me`, and `Comments::open` and `mirror::problem` by `/api/upkeep`. The tools `upkeep` and `highlighted` of `/mcp` ask `Comments::open` and `Highlights::shared`.

**What `GET /api/upkeep` tells whoever does not read a folder.** Nothing of the folder: no document of it is counted or named, in any of the lists. Two rules are its own.

*   **Why a part of the installation failed is for the owner.** `mirror`, `meaning` and `mail` are the words of the last failure of the mirror, of the search by meaning and of the email: what git, the model or the server of email said. They name the folder of the mirror on the disk of the server and the host of the model, and git may name the path of a document. The owner reads every document and is the one who repairs the installation, so the owner gets the words. Anyone else gets `The owner of the wiki sees why.` when a part failed, and the empty text when it did not.
*   **The list of what is linked and not written names no path inside a closed folder.** A link whose target is such a path, such as `[[staff/Pay]]` while `staff/` is closed, is left out, whether a document is there or not (`wiki::names_a_hidden_folder`). The two cases look the same, so the list does not say which paths of the folder exist, and the reader is not asked to write where they do not read. A link that finds a closed document by its name alone, such as `[[Pay]]`, and a link to one page that is closed in an open folder, stay in the list as links to nothing. That is how the page of the reader draws them and what `GET /api/document` says of them, and it is meant: leaving such a link out would tell the reader that a document answers to that name. The words listed are the ones of the link, written in a page that the reader reads.

`tests/shell.rs` asks the address as each role with two folders and one page closed, and `tests/mail.rs` with a server of email that does not answer. The tool `upkeep` of `/mcp` answers from the same list.

## Build, run and test

Rust 1.100.0, which `rust-toolchain.toml` names, a C compiler, Node 22.18 or later with pnpm, and a PostgreSQL: the installation uses 18, and the tests run on 17. Docker starts the PostgreSQL of `pnpm example`, of `pnpm start` and of the tests, unless you name one of your own.

```bash
pnpm install
pnpm example      # the wiki about card payments, in a database of its own
pnpm start        # your own wiki
```

Both build the screens and the program, start a PostgreSQL in Docker when none is named, and start the server ([the example and its database](#the-example-and-its-database)). What follows the name of the command goes to the server, so `pnpm start --sign-in` gives the owner a new address. By hand:

```bash
pnpm bundles                          # the scripts of the interpreter, in packages/engine/dist
pnpm build                            # the screens, in apps/web/dist
cargo build --release                 # target/release/wiki-pp
DATABASE_URL=postgres://wiki:password@localhost:5432/wiki cargo run -p wiki-pp-server
```

`pnpm bundles` builds the three scripts that the interpreter runs. They are not in git, and `cargo` packs them into the program. Without them the build stops and says: "The scripts of the interpreter are not built (packages/engine/dist/hljs.js is missing). Run `pnpm install` and `pnpm bundles` at the root of the repository, then build again." `pnpm program`, `pnpm check` and `pnpm check:rust` run it first. A build needs a C compiler, for the interpreter as for the cryptography.

Nothing watches the source: after a change, `cargo run -p wiki-pp-server` builds and starts the server again. `pnpm web` serves the screens with their source watched, and sends what they ask to a server at `127.0.0.1:4780`.

The server reads the variables of [the table of the README](quick-start.md). Four things about them:

*   **`DATABASE_URL` is required.** The server keeps nothing but in PostgreSQL. The migrations are a list of numbered statements, and a database that an older server made is brought forward when a newer one starts. A gap or a version newer than the server stops startup. See the [upgrade and recovery plan](online.md#update).
*   **`WIKI_DATA` and the screens are found from the folder where the server is started.** A compiled program has no file of its own to start from, so `data` and `apps/web/dist` are looked for in the current folder. Start it at the root of the repository, or name the folders.
*   **`WIKI_WEB`** names the folder of the built screens, for a server that does not run from the repository.
*   **`STATEMENT_TIMEOUT_SECONDS`** is how long PostgreSQL runs one statement of the server before it cuts it: 30 seconds when it is not set, and no limit with `0` ([a statement has a limit of time](#a-statement-has-a-limit-of-time)).

### The flags

| Flag | What it does |
|---|---|
| `--sign-in` | Gives the owner a new address to sign in, and forgets the password, the second factor and the sessions that the owner had |
| `--new-owner-address` | Prints such an address and ends, without listening. It is looked at first: with it, no other flag is read |
| `--example` | Fills an empty wiki with the 15 documents of `examples/payments` and one proposal of an agent, keeps the built stories in `data/example/stories`, and starts no mirror even when `WIKI_MIRROR` is set. It does not start on a database that holds another wiki |
| `--health` | Asks the server of this machine for `/health`, at the `HOST` and `PORT` of the environment, and ends: with 0 and no word when it answers 200, with 1 and one sentence when it does not or takes more than 3 seconds. It reads no database. The image uses it as its health check, so the image needs no `curl` |
| `--files-to-storage` | Moves the images and the files that the database holds to the bucket of `FILES_URL`, prints `Moved <n> versions of images and files to <the bucket>.` and ends. It ends with an error and a sentence when the installation names no bucket, when `FILES_URL` is not an address, and when the bucket refuses |

**The example needs a database of its own.** `--example` fills the database that `DATABASE_URL` names. `pnpm example` gives it one that holds nothing else ([the example and its database](#the-example-and-its-database)). By hand:

```bash
createdb -h localhost -U wiki wiki_example
DATABASE_URL=postgres://wiki:password@localhost:5432/wiki_example cargo run --release -p wiki-pp-server -- --example
```

**`--example` does not start on a database that holds another wiki.** Before this rule it filled any wiki that had no change yet, and `pnpm example` also passes `--sign-in`, which forgets the password, the second factor and the sessions of the owner: the address of a real wiki left in `DATABASE_URL` would have cost its owner the way in. The server now takes a database for the example in three cases only, and otherwise ends with 1, changes nothing, and says: "The database of DATABASE_URL holds a wiki that is not the example, so --example changes nothing in it and does not start."

*   **It has the mark of the example:** the row `example` of the table `settings`, which the server writes when it fills the example.
*   **It has no person and no agent at all:** a database that was just made. It is filled, and gets the mark.
*   **It holds an example of before the mark:** its first change is "Add the example about card payments" and it has the agent `example-agent`. It gets the mark.

A wiki with an owner and no document yet is refused: that is a real wiki on its first day. `fill` writes only into a wiki that has no document, so a second start leaves the example as people changed it. `tests/main.rs` has the three cases, a used wiki and a new one, and reads that nothing changed in them: the password, the session and the rows.

### What the server says and how it ends

The server prints, in this order: where the wiki is, the address for the owner to sign in when there is a new one, and one line for each thing that the installation does not have or names wrongly (the command line of chart++, draw.io, the bucket, the email, the mirror). The token of the owner is printed once, on the standard output, and is written to no log and to no error. `tests/main.rs` starts the program and reads both outputs.

*   **It ends with 0** after `--new-owner-address`, after `--files-to-storage`, and when it is told to end.
*   **It ends with 1 and one sentence** without `DATABASE_URL`, with a database that it cannot reach (the sentence does not hold the password of the address), with a `PORT` that is not a port, with a port that another program holds, with `--example` on a database that holds another wiki, and when it is asked to stop before it listens.
*   **SIGTERM and SIGINT** stop the listening at once. The requests that are being answered end, and the server ends after 2 seconds whatever is still open. Measured with a connection that sent nothing, one that was kept alive, half of a head and half of a body: it ends with 0, at once in the first two and after 2.0 seconds in the last two.

**Asked to stop before it listens,** such as while its database does not answer, the server ends at once with 1 and says "The wiki was asked to stop before it listened." It waits for the signal from its start. This matters in a container, where the program is the first process: Linux gives the first process no signal that it does not wait for. Before this the server waited for a signal only once it listened, and `docker stop` of a wiki whose database did not answer did nothing until Docker killed it: 3.1 seconds and the code 137 in the image, on Docker 29.10.2, which waited 3 seconds before it killed (a `sleep` as the first process took 3.4). With a small first process in front of the server, `init: true`, it took 0.1 seconds and the code 143. `deploy/compose.yml` has both: the rule and the small process. One place of the program waits for the signal and tells the server, so a signal that comes in the moment between the first answer and the server starting to wait for it is not lost: with two places waiting, one start in eighteen under load never ended.

**The port is held before the wiki is written.** The server takes its port before it makes the owner, before `--sign-in` forgets the password, the second factor and the sessions of the owner, and before `--example` fills the wiki. On a port that another program uses it ends with 1, says "Another program uses the port 4780. Choose one with PORT, such as PORT=4790.", and has written nothing but the tables, which every start makes or brings up to date. So the next start is still the first one, and prints the address of the owner. The address is made once and printed once, on the standard output: a start that made the owner and then failed to listen would leave an owner whose address nobody read. `tests/main.rs` starts the program on a taken port three ways, as a first start, with `--sign-in` and with `--example`, and reads that no owner was made, that the address the owner had still opens the wiki, and that nothing was filled. What a start says, the address of the wiki, the address of the owner and its notes, is written to the output at once, so a program that reads the first line finds the address of the owner under it.

The pool uses [PostgreSQL TLS](online.md#postgresql-over-tls) through Rustls.
Use `sslmode=verify-full` in `DATABASE_URL` for a remote server. The default
`prefer` permits the local Compose database to decline TLS. A private CA in
`sslrootcert` is loaded once when the pool is built. The database connector
checks the server name on each new connection. Run `tools/test-postgres-tls.sh`
with Docker and OpenSSL to test migrations, two encrypted sessions, channel
binding, direct TLS on PostgreSQL 17, certificate refusal and a plaintext server.

### The tests

```bash
pnpm check             # the types, the tests of packages/core and apps/web, the build of the screens, then the Rust checks
pnpm check:rust        # only: cargo fmt, cargo clippy, cargo test, cargo deny
tools/linux/check.sh   # pnpm check on Linux, in a container
```

On 2026-12-26 `pnpm check` ran 1,230 tests of the TypeScript in 15 files and 880 tests of Rust, of which 100 are the examples of the documentation; one more, a measurement of `tests/together.rs`, is left out ([the switch](#the-switch)).

The tests of the server need a PostgreSQL. `TEST_DATABASE_URL` names one that may create databases. Without it, `tools/test-db.sh` starts a container named `lonely-wiki-test-db` on `127.0.0.1:54330`, with its data in memory, and prints its address. `tools/test-db.sh --stop` removes it. To run one test file by hand:

```bash
TEST_DATABASE_URL="$(tools/test-db.sh)" cargo test -p wiki-pp-server --test groups
```

Each test has a database of its own. The first test migrates a template database, named after the migrations, so a new migration makes a new template. Every test then asks PostgreSQL for a copy of it, which is much faster than migrating again, and drops the copy at the end.

The tests of the stories run a script for `/bin/sh` in the place of the command line of chart++. Nine of them need the real one: four stories, each asked of the module and then through the addresses, and a story of megabytes that is saved and played. They find it in `LONELY_CHART_BIN`, then in `data/bin/chart-pp`, then in a checkout of chart++ beside this one, and without it they are skipped and say so. One test of the export opens the archive with `unzip`, and is skipped on a machine that does not have it. The tests of the email that leaves start a server of email inside the test, on `127.0.0.1` and without TLS, and read the message that arrives: no test asks another machine. The tests of the mirror need `git`. Each makes its folder in the folder of temporary files of the system and not under `target`, which is inside a checkout: a command of git that finds no repository where it runs looks for one above. They refuse to run when a variable such as `GIT_DIR` would send git to another repository.

**What the tests are held to.** This server took the place of one written in Node, and most of what its tests expect is what that server answered. Five things hold the answers:

*   **`fixtures/core/`,** 8 files, holds the cases that the two languages must agree on. `crates/core/tests/fixtures.rs` and `packages/core/test/fixtures.test.ts` read the same files, so `packages/core` and `crates/core` cannot come apart without a test failing. The TypeScript writes them: `UPDATE_FIXTURES=1 pnpm vitest run packages/core/test/fixtures.test.ts`.
*   **`fixtures/server/migrations.json`** holds every published migration, as a list of statements for each number. `tests/migrations.rs` fails when `migrations.rs` says one of them differently, leaves one out, or has one that the file does not. After a migration is added at the end of `migrations.rs`, `UPDATE_FIXTURES=1 cargo test -p wiki-pp-server --test migrations the_published` adds it to the file, and changes nothing that the file already holds. So the rule that a published migration is never edited has a test.
*   **`fixtures/server/`,** its other 11 files, holds what the Node code answered for the modules that take a text and give a text, `merge`, `related`, `mentions`, `files` and `stories`, on inputs written by hand and made by chance from a seed, and for seven things more. `follows.json` is the folder of a path. `mail.json` is the subject and the text of 369 messages, in both languages. `notices.json` is not made of calls: the Node code lived twelve short stories through its real modules, and the file keeps the rows that were written, what `notices` was told, every answer it gave and every message that went out. The tests put the same rows in a database, tell the module the same, and compare each answer. `highlights.json` is the text of 486 pieces of HTML and of 1,605 pages, and 521 passages found or refused. The answers of the 44 pieces that hold `&constructor;` were written by hand, with the name as it is written: the Node code answered `function Object() { [native code] }` for it. `public.json` is 50 values as text of HTML, 41 headers `Accept-Language`, 625 days in both languages, and a wiki that lived, with the rows it wrote and the bytes of 184 answers. `together.json` is 839 cases of `yjs`, `lib0` and `y-protocols` ([writing together](#writing-together)).
*   **`crates/server/tests/node/`,** 6 files, holds what the Node code answered for the modules whose other side is another server: the signatures of `aws4fetch`, what `jose` said of 164 tokens, the passages and the vectors of the search by meaning, the papers of Crossref. `example.json` has the edits of the example, the rows of a wiki after it was filled, and the commits that the mirror of the Node server wrote for that wiki and for three changes after it, with the clock of the revisions fixed. `mcp.json` has what the Node server answered at `/mcp` ([the layer for agents](#the-layer-for-agents)).
*   **`fixtures/markdown/`,** 24 files, holds what the Node server answered for 6,605 pages, and for the libraries that read an address in a text. `crates/server/tests/markdown.rs` and the tests beside `markdown/linkify.rs`, `mdurl.rs`, `punycode.rs` and `unicode.rs` ask this server the same. [The pages](#the-proof) says what is in them.

**Nothing writes those files again, but for the first two.** The scripts and the tests that wrote the others ran the Node server, and left with it. A fixture says what the Node server answered on its last day, and the tests catch a change of behavior that nobody meant. When a change is meant, change the expected answer in the file, in the same commit as the code, or make the test write its own file, as the tests of `packages/core` and of the migrations do. Each fixture names the script that made it, in its field `about` or `made`, and two tests read that name: the names stay as history.

**`fixtures/engine/` is written by a script that stays.** It holds what highlight.js, KaTeX and Mermaid answer in Node for 6,988 inputs, and `tests/engine.rs` and `tests/mermaid.rs` ask the interpreter the same.

```bash
pnpm bundles && node tools/fixtures/engine.mjs    # fixtures/engine/*.json
```

The script takes the three libraries from `packages/engine`, which are the versions that the server packs, and asks them in Node. It was kept at the switch, and pointed there from the packages of the Node server, for two reasons. The answers come from another engine of JavaScript, V8, where the server runs the libraries in QuickJS-NG: the files are a second opinion, and not the server agreeing with itself. And a new version of a library answers thousands of inputs in another way, which a script can write again and a person cannot. Run it after the version of a library changes in `packages/engine/package.json`, and read the difference. A test fails when the versions that a file names are not the ones inside the server. The diagrams of the pages of `docs/` are among its cases, as they were when it last ran: the tests read the copy in the file, so a change to a page breaks no test.

## The crates

Only permissive licenses. `cargo deny check licenses` runs in `pnpm check` with `deny.toml`, which allows MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, Zlib, Unicode-3.0 and CDLA-Permissive-2.0, and nothing with a copyleft. No crate under MPL-2.0 is in the tree.

| Crate | License | Used by | Why |
|---|---|---|---|
| `axum` 0.8 | MIT | server | The addresses and the middleware, on `tokio` and `hyper`. Without its default features: only HTTP/1, the query and the `tokio` listener |
| `tokio` 1 | MIT | server | The runtime: the network, the timers, the signals, and the threads where a fingerprint is computed. With its `process` and `io-util` features in the server, for the command line of chart++ |
| `tokio-postgres-rustls` 0.14 | MIT | server | TLS for PostgreSQL connections and SCRAM channel binding |
| `percent-encoding` 2 | MIT or Apache-2.0 | server | Decode the TLS parameters of the PostgreSQL URL |
| `tokio-postgres` 0.7 | MIT or Apache-2.0 | server | The client of PostgreSQL. A statement is plain SQL with `$1`, and a row is read by the names of its columns |
| `deadpool-postgres` 0.15 | MIT or Apache-2.0 | server | The pool, with a cache of prepared statements for each connection |
| `serde` 1, `serde_json` 1 | MIT or Apache-2.0 | core, server | JSON in and out. `serde_json` keeps the order of the keys, as JavaScript does |
| `scrypt` 0.12 | MIT or Apache-2.0 | server | The fingerprint of a password, in the format that the Node server wrote, so the passwords of before 2026-12-25 still match |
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
| `opentelemetry`, `opentelemetry_sdk`, `opentelemetry-otlp` 0.33 | Apache-2.0 | server | [Logs, metrics and spans](telemetry.md) for an optional OTLP collector |
| `reqwest` 0.13 | Apache-2.0 or MIT | server | The blocking HTTPS client on the OTLP workers, with redirects off |
| `opentelemetry-proto` 0.33, `prost` 0.14 | Apache-2.0 | tests | Read the three protobuf messages captured by the test collector |
| `hyper-rustls` 0.27, `rustls` 0.23 | Apache-2.0 or ISC or MIT | server | TLS for those requests, in Rust: no OpenSSL of the system is linked. The key exchange that resists a quantum computer is preferred |
| `aws-lc-rs` 1 | ISC and (Apache-2.0 or ISC). Its `aws-lc-sys` adds MIT and BSD-3-Clause | server | The cryptography of `rustls`, identity provider token signatures and authenticated encryption of AI credentials. It compiles C: the build needs a C compiler |
| `webpki-roots` 1 | CDLA-Permissive-2.0 | server | The certificates that Mozilla trusts, compiled in, so the server does not depend on the files of the machine |
| `lettre` 0.11 | MIT | server | Speaks SMTP to the server of email, over the `rustls` and the `aws-lc-rs` of the rows above. Only its features `smtp-transport`, `tokio1-rustls`, `aws-lc-rs`, `webpki-roots` and `hostname`: no writer of messages, no file or `sendmail` transport, no pool, no native TLS |
| `rquickjs` 0.15.0 | MIT; it carries QuickJS-NG, MIT | server | The interpreter of JavaScript of `engine/`. It gave the same bytes as Node for the three libraries, stops a call at a limit of time or memory, and goes on afterward ([decision 13](decisions/0013-three-libraries-run-in-an-interpreter-inside-the-server.md)) |
| `entities` 1.0.1 | MIT | server | The table of the names of HTML entities, `&amp;` and 2,124 more, for the Markdown |
| `nix` 0.32 | MIT | server, on Unix | SIGTERM for a command of git that takes too long: git then removes its lock, where one that is killed leaves `index.lock` and every command after it fails. The standard library and `tokio` only kill. Only its `signal` feature. It brings `cfg_aliases` (MIT) |
| `futures-util` 0.3 | MIT or Apache-2.0 | server | `join_all`, to check the edits of a change and build its stories side by side. Only its `alloc` feature. It was in the tree already, under `hyper-util` |
| `yrs` 0.28 | MIT | server | The text of a session of writing together: the port of Yjs in Rust, which reads and writes the updates of the `yjs` of the browser. Only its feature `sync`, which lets a document be held by the threads of `tokio`. Not its `yrs::sync` module for the cursors, which does not follow `y-protocols` ([Writing together](#writing-together)) |
| `axum` with `ws`, which brings `tokio-tungstenite` 0.29 and `tungstenite` 0.29 | MIT, and MIT or Apache-2.0 | server | The WebSocket of a session. `tungstenite` is named by the server to read why a message was refused, so that a message that is too long closes with 1009. Without TLS and without compression |
| `hyper` 1 | MIT | server | Already in the tree under `axum`. Named to write the words of a refusal, `HTTP/1.1 403 Refused` |
| `tower` 0.5, `http-body-util` 0.1 | MIT | the tests of the server | Call the application without a socket, and read a body |
| `tokio-tungstenite` 0.29 | MIT | the tests of the server | The browser of the tests of writing together: a WebSocket over a real connection. `futures-util` gets its `sink` feature for it |

The scripts of the interpreter are built from npm packages. `packages/engine` pins them, KaTeX and Mermaid in the versions that the screens draw with, and its build refuses a package whose license `deny.toml` does not allow:

| Package | License | What the interpreter does with it |
|---|---|---|
| `highlight.js` 11.13.0 | BSD-3-Clause | Colors a block of code: `highlight.js/lib/common` |
| `katex` 0.19.1 | MIT | Draws a formula |
| `@vscode/markdown-it-katex` 1.1.2 | MIT | Its two renderers write the HTML around a formula, and the formula in the color of an error |
| `mermaid` 13.0.0 | MIT | Reads a diagram. It brings 37 packages into its script |
| `rolldown` 1.5.0 | MIT | Builds each script. It is the bundler that the screens are built with, and is not in a script |

The notices of the licenses of the 41 packages inside the scripts are at the top of each script, so inside the program, and in `packages/engine/dist/NOTICES.txt`.

Nine choices have a reason that is not in the table:

*   **`tokio-postgres` with `deadpool`, and not `sqlx`.** The server writes plain SQL with `$1` and reads rows by name, as the Node server did. `tokio-postgres` does exactly that, with a small tree of dependencies and no macro. `sqlx` without its macros gives no check that this one lacks, and brings more. The cost: the Rust type of a parameter must be the one PostgreSQL expects (see [SQL](#sql)).
*   **Markdown is a port by hand, and no crate.** The HTML of a page has to be the bytes that markdown-it 15.1.0 writes, with addresses found as linkify-it finds them, the notes of `markdown-it-footnote`, the formulas found as `@vscode/markdown-it-katex` finds them, and the rules of the wiki between them. Four crates were given 1,154 texts, the 652 examples of the CommonMark specification among them, and compared with markdown-it with raw HTML off:

    | Crate | License | Same HTML, addresses not looked for | Same HTML, as the Node server set markdown-it up |
    |---|---|---|---|
    | `markdown-it` 0.6.1 | MIT | 1,129 | 1,096 |
    | `comrak` 1.4.0 | BSD-2-Clause | 929 | 897 |
    | `markdown` 1.0.0 | MIT | 860 | 875 |
    | `pulldown-cmark` 0.13.6 | MIT | 842 | 799 |

    The closest, `markdown-it`, is a port of the same library, last released in July 2024. It finds addresses with another algorithm, draws tables and empty quotes differently, and its footnotes agreed on 8 texts of 26. Closing those differences means changing its insides in a fork, with every rule of the wiki written against its tokens. The port by hand is the JavaScript line for line, which is what the tests then prove: it gives the same HTML for all 1,154 texts. `ammonia` is not needed: no HTML that a page writes reaches the reader, since every `<` of a page is written as `&lt;`.
*   **XML and YAML.** `xml.rs` is a port by hand of `fast-xml-parser`, the reader of `packages/core`, because the problems of a diagram quote its messages. For YAML the events come from `saphyr-parser` and `yaml.rs` builds the values by the rules of `yaml`, the library of `packages/core`. The message of a YAML error is not the same text in the two languages, so the fixtures compare its start only.
*   **The comparison of lines, by hand.** Whether two edits of a page meet depends on which lines each is said to replace, and two programs that both find a shortest difference do not always find the same one. `merge.rs` holds the search of `diff` 9.0.0 written again, about 150 lines, with the same choice where two paths are as long. It was measured on 2026-12-24: for the 2,026 comparisons of `fixtures/server/merge.json`, the port gives what the package gives every time, and `similar` 3.3.0 (Apache-2.0) gives it 1,726 times with its Myers, 1,727 with its patience and 1,873 with its LCS. With 30,000 generated merges in the place of the 1,000 that are kept, the port agrees on all of them and on their 60,026 comparisons.
*   **The zip, by hand.** A zip without encryption, without parts and without the 64-bit fields is a header before each file, a directory and an end: about 100 lines over `flate2`, which the tree has already. The `zip` crate 9.10.1 (MIT) also reads archives and brings features and dependencies that the export does not use. The archive is held to what `fflate` wrote for the Node server, entry by entry, in `fixtures/server/files.json`, and is opened by `unzip -t`.
*   **`hyper-util` with `hyper-rustls` for application requests.** The optional OTLP exporter uses a separate blocking client on its worker threads. The five modules ask for little: a GET, a POST or a PUT with a few headers, a time limit, a limit on what is read of the answer, and one of three behaviors when the answer sends the wiki elsewhere. No cookie, no proxy, no compression, no HTTP/2. `hyper` and `tokio` are in the tree already, so the smaller client adds 13 crates to the 151 of the server. `reqwest` was not added to the server to count them: in the program below it brings 41 crates more than the smaller client. Measured on 2026-12-24 with a program that only makes one request over TLS (macOS arm64, release, stripped), against the same program with `tokio` alone at 581,936 bytes and 2.49 MB of memory:

    | Client | TLS provider | Bytes | Memory after one request | Crates |
    |---|---|---|---|---|
    | `hyper-util`, `hyper-rustls` | `ring` | 2,140,400 | 3.23 MB | 44 |
    | `hyper-util`, `hyper-rustls` | `aws-lc-rs` | 3,582,448 | 3.34 MB | 43 |
    | `reqwest` 0.13 | `ring` | 2,739,664 | 8.09 MB | 85 |
    | `reqwest` 0.13 | `aws-lc-rs` | 4,165,104 | 8.21 MB | 84 |

    What `reqwest` gives and the wiki now writes itself is in `fetch.rs`: following a redirect as `fetch` does, the time limit, and the limit of an answer.
*   **`aws-lc-rs`, and not `ring`.** `rustls` 0.23.48 marks its `ring` provider as deprecated, because `ring` has no key exchange that resists a quantum computer. Node 26 agrees on `X25519MLKEM768` with a server that has it, so a server on `ring` would have asked the same servers with a weaker handshake than the Node server did. `aws-lc-rs` also verifies the signatures that `jose` verified for the Node server and `ring` does not: `ES512` and the three `ML-DSA`. The cost is 1.4 MB of binary in the program above. `cargo deny check licenses` passes with the `deny.toml` that existed.
*   **The token of the identity provider is verified by the wiki's own code, and not by `jsonwebtoken`.** `jsonwebtoken` 12 does not verify `ES512`, the name `Ed25519` or `ML-DSA`, which `jose`, the library of the Node server, does, and its rules for the claims, for the choice of a key in a set and for a header are not those of `jose`: a token that one believes the other refuses. Its feature for cryptography in Rust adds about 47 crates. The rules of `jose` that the Node server relied on are some 250 lines, written out in `oidc.rs` over the signature checks of `aws-lc-rs`, and held to `jose` by the 164 tokens of `tests/node/oidc.json`.
*   **The Model Context Protocol is written by the wiki's own code, and not by `rmcp`.** `rmcp` is the SDK of the protocol in Rust, under Apache-2.0. It could not give the answers of the Node server byte for byte, which the port had to give, and it adds 45 packages. [The layer for agents](#written-in-the-module-and-not-with-rmcp) has the comparison. No crate entered for `mcp`.
*   **`lettre` for the conversation with the server of email, and the message written by hand.** `lettre` is the SMTP client that most Rust programs use, under MIT, and it runs on `tokio` and on the `rustls` that the tree has. Its feature `builder`, which writes a message, needs `quoted_printable`, whose license is 0BSD. That license is permissive and `deny.toml` does not allow it, so the feature stays off and `mail.rs` writes the message: eight headers in the order of `nodemailer`, a subject and a name outside ASCII as the encoded words of RFC 2047, and the text as 7bit when it is ASCII in short lines, as base64 when more than a third of it is outside ASCII, and as quoted-printable otherwise. It is under 200 lines, and a message is always ASCII, so every server takes it. `mail.rs` also uses the connection of `lettre` and not its transport. The transport signs in whenever it has a user, and the wiki signs in only when the server says that it takes a sign-in, as `nodemailer` did for the Node server. And each step is named in the reason of a failure, with the password taken out, which needs the steps one by one. Measured on 2026-12-24 (macOS arm64, release, stripped): the server grows from 7,838,816 to 8,343,488 bytes, 0.5 MB, with `notices`, `mail` and the 5 crates that `lettre` adds to the 164 of the server (`lettre`, `email_address`, `nom`, `hostname`, `futures-io`). Before the modules that speak to other servers were in the tree, the same change took the server from 4,438,704 to 7,394,736 bytes with `aws-lc-rs` and to 5,985,312 with `ring`: nearly all of the growth is TLS, which the server now has for another reason.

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

| File of `crates/server/src/markdown` | What it holds |
|---|---|
| `mod.rs` | `render_page`, `words_of`, `mermaid_of`, `slug`, `page_url` |
| `chain.rs`, `block.rs`, `inline.rs`, `render.rs`, `token.rs`, `common.rs` | A port of markdown-it 15.1.0 as the Node server set it up, of the notes of `markdown-it-footnote` 4.1.0 and of how `@vscode/markdown-it-katex` 1.1.2 finds a formula, and the rules of the wiki: tasks, `[[links]]`, blocks named by a kind of diagram, links to other sites |
| `linkify.rs`, `mdurl.rs`, `punycode.rs`, `unicode.rs` | Ports of linkify-it 6.1.2, mdurl 2.1.0 and punycode.js 2.3.1, and the classes of characters of uc.micro 3.0.0 |

*   **`render_page` waits for the interpreter without holding a thread of the server.** It reads the text, asks the interpreter for the colors of each block of code and the drawing of each formula, and then writes the HTML. Reading and writing are plain Rust and take the time in the tables below.
*   **Each library has an interpreter of its own, on a thread of its own,** made the first time the library is asked for and kept. A wiki without a diagram never loads Mermaid.
*   **The interpreter is a `Part` of the state:** `state.part::<Engine>()`. A `Wiki` that was made without a server, as a test makes one, asks `Engine::shared()`, one engine for the whole program.
*   **Seven things ask it.** Six draw a page: `GET /api/document`, `POST /api/preview`, which draws a text that is being written with the links that whoever asks may follow, the check of a change, the comments, the highlights and the public pages. And `Wiki::mermaid_problems` checks a `.mmd` document and each diagram of a page before a change is saved.
*   **A block named by a kind of diagram is a place.** `render_page` asks the rule of `crates/core/src/blocks.rs` which fences of the page are diagrams, and writes for each one that is not Mermaid an empty `<div class="diagram-block">` with the kind, the number of the block and the text, escaped, in attributes ([a diagram in the text of a page](architecture.md#a-diagram-in-the-text-of-a-page)). The Node server wrote such a block as code, so the pages of `fixtures/markdown/` hold no such block: `tests/markdown.rs` and `tests/blocks.rs` cover it.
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

The pages of `fixtures/markdown/` were written by tools that asked the Node server, and the tests ask this server the same and compare every byte. A long answer of a generated family is kept as its SHA-256 and its length. Those tools ran the markdown-it of the Node server and left with it, so the pages are a record ([the tests](#the-tests)). The tool of `fixtures/engine/` stays.

| Family of `fixtures/markdown` | Pages | What is in it |
|---|---|---|
| `commonmark` | 440 | Every construct of CommonMark, section by section. The cases were written for this project: the examples of the specification are under a share-alike license and are not copied |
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

The families `files` and `shuffled` hold the files as they were when the tool last ran, and the tests read the copy in the fixture, so a change of `docs/` breaks no test.

For each page six answers were compared with the Node server, and are now expected of this one: the HTML, the headings, the diagrams, and the first words three ways. **All 6,605 pages agreed on all six.** So do the 69 anchors and addresses of `names.json`, the 13,035 cases of the libraries that read an address, and the answers of the interpreter, with the differences that [what changed from the Node server](#what-changed-from-the-node-server) lists.

Three longer comparisons were made with the Node server and are not kept:

*   **510,000 generated pages,** in five runs with other seeds. The first run found two pages that differed, both by one rule of the notes; it was corrected, and all agreed afterward.
*   **The 652 examples of the CommonMark specification** and 502 other texts of the tests of `pulldown-cmark`, read from the copy that `cargo` keeps on the machine. All agree.
*   **360,000 texts given to the libraries that read an address.** All agree.

A file of more pages, in the form of the fixtures, is still read by `MARKDOWN_MORE=/tmp/more.json cargo test --release -p wiki-pp-server --test markdown more`. The tool that wrote such a file left with the Node server.

The tests also pass on Linux ([the checks on Linux](#the-checks-on-linux)).

### What it costs

Measured on 2026-12-24 on an Apple M3 Max, with release builds and Node 26.13.1. The columns of Node are of the server that this one replaced. "Again" is the median of 30 more draws of the same page, with the answers of the interpreter kept.

| Page | Rust, first draw | Rust, again | Node, first draw | Node, again |
|---|---|---|---|---|
| The eight pages of `examples/`, 154 to 1,019 bytes | 0.007 to 1.2 ms, and 29 ms and 13 ms for the two that load a library | 0.004 to 0.025 ms | 0.08 to 3.7 ms | 0.03 to 0.30 ms |
| `docs/server-in-rust.md`, 28 kB | 1.7 ms | 0.52 ms | 1.8 ms | 1.13 ms |
| `docs/architecture.md`, 62 kB | 2.2 ms | 0.65 ms | 13.6 ms | 1.54 ms |
| A page of 128 kB and 4,250 lines, no code and no formula | 9 ms | 7.5 ms | 44 ms | 18.5 ms |
| A page with 100 blocks of code and 300 formulas, 32 kB | 240 ms with the two libraries to load, 155 ms with them loaded | 0.43 ms | 63 ms | 17 ms |

*   **The Node server paid 91 ms before its first page,** to load its libraries. This server pays for a library when a page first needs it: 14 ms for highlight.js, 24 ms for KaTeX, 175 ms for Mermaid.
*   **A new block of code costs about 0.15 ms and a new formula 0.25 ms** in the interpreter. That is the last row: with the libraries loaded and no answer kept it takes 155 ms where Node, once warm, took 17 ms, nine times slower. With the answers kept it takes 0.43 ms, forty times faster.
*   **Thirty-one hostile pages,** such as 50,000 `[` or 5,000 addresses, took from 0.1 to 31 ms, and none took longer than in Node.

Resident memory of a program that draws pages, after each step:

| Step | Linux arm64, in a container | macOS |
|---|---|---|
| Before any page | 3.8 MB | 7.7 MB |
| The pages of `examples/` without code or formulas, 50 times | 5.8 MB | 10.4 MB |
| The ones with code or formulas, 50 times | 13.4 MB | 19.3 MB |
| The first check of a diagram | 43.9 MB | 62 MB |
| The page of 128 kB, 100 times | 65 MB | 340 MB |

The last row is the reading of a long page, not the interpreter: its tokens take about 10 MB while it is drawn. Linux gives that memory back. The allocator of macOS kept 260 MB of it after a hundred draws, and no more after six hundred. In the server itself on Linux the same page leaves about 4 MiB, drawn once and kept ([memory that is held, and the C library](#memory-that-is-held-and-the-c-library)).

The program `wiki-pp` itself, built for release and asked at its addresses on macOS, held 9.9 MB when it started, 13.1 MB after the pages of `examples/` without code or formulas were drawn 50 times at `POST /api/preview`, 22.5 MB after the ones with code or formulas, and 65.1 MB after the first diagram was checked at `POST /api/check`, which took 181 ms; a second diagram took 4.5 ms. `docs/architecture.md` drawn 100 times at the address took 2.7 ms each, with the search for its links in the database, and left 66.7 MB. A page of 134 kB drawn 100 times left 80.6 MB.

The program `wiki-pp` built for release is 9,117,952 bytes without the pages, with `Wiki::mermaid_problems` empty and no `POST /api/preview`, and 11,702,352 bytes with them: 2.58 MB more, of which 1.04 MB are the three scripts.

### What the image needs for the pages

Three things of [the image](#the-image) are there for the pages:

*   A stage with Node runs `pnpm install --frozen-lockfile` and `pnpm bundles`. It needs `deny.toml`, which the build of the scripts reads for the licenses that are allowed.
*   The stage that runs `cargo build --release` copies `packages/engine/dist` first, and needs a C compiler.
*   The image carries `packages/engine/dist/NOTICES.txt` beside the program, in `/usr/share/doc/wiki-pp`.

## How a module is written

**A module owns its file.** For a module `name`: `crates/server/src/name.rs`, or a folder `name/` when it is large, its tests in `crates/server/tests/`, the dependencies in the two `Cargo.toml`, and its rows in this page. It adds no field to `state.rs` and edits no file of another module, which is what lets several modules be written at the same time.

**The answers are a contract.** The screens and the agents read the status of an answer, its JSON with the keys in their order, and the words of an error. The fixtures hold them as the Node server gave them ([the tests](#the-tests)). A change to one of them is a change of behavior: it is made on purpose, with its test and its page.

### Names

A file has the name of its module. Where a rule exists in `packages/core` too, the function has the name of the TypeScript one in snake case: `filesOfStory` is `files_of_story`. A comment says the rule and its reason in plain words. Every public item has a doc comment (`missing_docs` is an error), and `unsafe` is forbidden.

### Errors

`errors::Result<T>` everywhere. `Error::wiki(status, message)` answers `{"error": message}` with that status, and `with_details` adds `details`. Anything else, such as an error of the database, becomes `Error::Internal` with `?`: it is written to the log and answered as 500 with `The wiki failed to answer. The error is in its log.`, so nothing of the inside leaves. No `unwrap`, `todo!` or `unimplemented!` outside the tests: clippy refuses them.

### State and parts

A handler takes `State(state): State<AppState>`. The state has `config()`, `db()` and `principals()`. A module that keeps something for as long as the server runs, such as a cache, a clock or a sender of email, makes it a `Part` in its own file and reads it with `state.part::<Mine>()`. The part is made the first time someone asks. A test puts its own with `state.put(...)`. So no module adds a field to `state.rs`.

### Addresses

`routes()` of a module returns its addresses, and `app.rs` merges them into the application. The comment at the top of each file lists the addresses that the module owns. An address that needs several modules belongs to `shell.rs`.

```rust
async fn set_visitors(State(state): State<AppState>, User(user): User, input: Input) -> Result<Response> {
    require_role(&user, Role::Owner)?;
    let On { on } = input.read(&object([("on", boolean())]))?;
    state.principals().set_public(on).await?;
    Ok(reply::json(&json!({})))
}
```

*   **Who asks.** Everything under `/api`, `/render` and `/raw` asks for a sign-in before the handler runs, except the addresses in `auth::OPEN`. `User(user)` is who asks, a visitor included. `require_role` and `at_least` ask for a role, and `auth::person` refuses a visitor and an agent.
*   **The body.** `Input` holds the bytes. `input.read(&schema)` checks them when the handler asks, so the role is refused before the body. A schema is built with `object`, `string`, `int`, `boolean`, `one_of`, `array`, `union` and `.max()`, `.min()`, `.optional()`, `.nullable()`, `.default()`, and says what `zod` 4 said for the Node server when the body is wrong, so the words that the screens show are the ones of before. `read_or_empty` is for the address that takes no body or any.
*   **A number in the address.** `auth::number` reads it as `Number()` of JavaScript does and refuses what is not a whole number.
*   **A value of the question of the address.** `auth::query(raw, "path")` reads it as Hono read it for the Node server: the first value that has the name, a `+` as a space, and an escape that is not one left as it is written. The handler takes `RawQuery(raw)`. Every module calls this one function.
*   **A path that no document can have.** PostgreSQL holds no text with the character U+0000, so no document is at a path that has it. `Wiki::read`, where every address that reads a document by its path ends, answers 404 for such a path as for any path that names nothing, and does not ask the database: `GET /api/document`, `/api/history`, `/api/story`, `/api/comments` and `/api/highlights`, and `POST /api/read`, `/api/favorite` and `/api/follow`. An address of the screens with that character, such as `/w/Home.md%00`, is answered 404 with `Not found`, as a file of the screens that does not exist. An address of the screens with an escape that is not one, such as `/w/%ZZ`, is not an address: it is answered 400 with `The address has an escape that is not one.` `tests/shell.rs` asks each of them as the owner, a reader, an agent and a visitor of a public wiki.
*   **A text or a number that the database does not hold.** PostgreSQL holds no text with the character U+0000, and a number of a comment, a revision or a change is an integer of 32 bits. A request that brings such a text anywhere, in its body or in its address, is answered 400 with `A text of the request has the character U+0000, which the wiki does not keep.`, and one that brings such a number is answered 400 with `A number of the request is outside what the wiki holds.` Nothing of the request is kept: a publication is one transaction, and it is taken back. The first is said where the error of PostgreSQL becomes an answer (`errors.rs`), so no address has to look for the character itself, and the second where a number of a request becomes one of the database (`db::int`, and `input.rs` for a number that the code reads). A tool of `/mcp` says the same sentences. The content of a document with that character is refused before, as a problem of the change: `The content holds a NUL character.` `tests/shell.rs` sends the character in the words of a search, the status of the changes, the message of a change, a comment, the name of an access and a rule of folders.
*   **The answer.** `reply::json`, `reply::text` and `reply::html`. JSON is written as `JSON.stringify` writes it, so `1.0` is `1`.

### SQL

`Db` and a transaction both have `query`, `first`, `one`, `execute` and `json`, from the trait `Queries`, so a function that takes `&impl Queries` runs inside a transaction or outside one.

*   **A transaction** is `let tx = db.begin().await?;`, the statements on `tx`, then `tx.commit().await?`. A transaction that is dropped without a commit is rolled back, so `?` in the middle is safe.
*   **The type of a parameter** is the one PostgreSQL expects: `i32` for `int`, `&[i32]` for `int[]`, `&str` for `text`, `db::Moment` for `timestamptz`, `db::Day` for `date`. A wrong type is an error when the statement runs, not when it compiles, so every statement needs a test that runs it. A number of a body is an `i64`: `db::int` and `db::ints` make it an `i32`, or the error that PostgreSQL gives for a number that is too large for the column.
*   **A row as JSON.** `json` and `row_to_json` give a row as the screens expect it, which is how `pg` of Node gave it: an `int` as a number, a `bigint` as text, a `timestamptz` as the ISO text with milliseconds. Use them where an answer is the rows as they come.
*   **A migration** is added at the end of `migrations.rs`, and then to `fixtures/server/migrations.json` ([the tests](#the-tests)). A published one is never edited.
*   **A statement that may take long** needs a decision. Every statement of a pool is cut at the limit of the installation, 30 seconds unless it names another ([a statement has a limit of time](#a-statement-has-a-limit-of-time)). A transaction that is known to be long says `set local statement_timeout = 0` first, as `Db::migrate` does, and the page says why.

### What one module tells the others

When a change is published, proposed or decided, `wiki` calls `events::changed`. A new comment calls `events::commented`. These call one function of each module that listens: `notices`, `mail`, `webhooks`, `together`, `mirror`, `meaning`, `stories`, `store` and `public`. A module that wants to hear adds its call in `events.rs`, and whoever calls the event does not change.

### Another server

A module that asks another server builds a `fetch::Request` and gives it to the sender of `fetch::of(&state)`. The request says how long it waits, how much of the answer it keeps (`Keep::AtMost(bytes)`, and an answer that is larger fails), and what a redirect does: `Redirect::Follow`, as `fetch` of a browser does, `Redirect::Refuse`, which fails, and `Redirect::Leave`, which gives the answer as it came. The size of every answer is limited. A test gives the module a sender of its own with `fetch::sender_of`, or starts a listener on this machine: no test asks another machine. `fetch::number`, `fetch::string` and `fetch::base64` read a value of an answer as `Number()`, `String()` and `Buffer.from(text, "base64")` of JavaScript do.

### Time and chance

What depends on the time takes a `passwords::Clock`, so a test moves it. `Principals::with_clock` shows how. Random bytes come from `getrandom`.

A test that moves a clock says by that same clock when a row was written, and not with `now()` of the database, which is the clock of the machine: the two drift apart as the days pass. `tests/reads.rs` has both cases. What nobody opened in ninety days is counted by the clock of the readings, so its tests age a document with `written_before`, which counts back from that clock. What nobody changed in a year is asked of the database's own clock, so its test ages a document with `aged`, which counts back from `now()`. A test that aged its documents by the machine and counted by a clock fixed at 2026-12-23 would have failed from 2027-04-23 on.

### Tests

The tests of a module are in `crates/server/tests/<name>.rs` and start with `mod kit;`.

*   `Kit::new().await` gives a new database, the application and a clock. `Kit::with(|config| ...)` changes the configuration first. The pool of a kit has the limit of time of that configuration, 30 seconds for a statement, as the pool of a server.
*   `kit.ask(method, path, cookie, body)`, `kit.bearer(token, path, body)` and `kit.send(...)` call the application without a socket and give an `Answer` with `status`, `json()`, `error()`, `header()` and the cookies.
*   `kit.create(name, kind, role, email)` gives access, `kit.enter(body)` signs in, `kit.later(milliseconds)` moves the clock.
*   `kit.state` is the state of the server, `kit.db()` its database and `kit.now` its clock. A test gives a module its own part with `kit.state.put(...)`, and a clock that reads `kit.now`.
*   A helper that the tests of one module need goes in that test file. `kit/mod.rs` changes only for what every module needs.
*   A test file may start with `#![allow(clippy::unwrap_used, reason = "...")]`: a helper of a test fails the test.
*   A function that takes a text and gives a text has its cases in `fixtures/server/<name>.json`. A test file that asks no database does not say `mod kit;`.
*   A new test says what the module should answer, in the test. A fixture changes only with a change of behavior that is meant ([the tests](#the-tests)).

## Writing together

The text of a session is a document of `yrs` 0.28.2, the port of Yjs in Rust, and the browser holds a copy in `yjs`. The two understand each other for the documents of the wiki, and the bytes that the server sends are the bytes that the Node server sent, which kept the text in `yjs` too. This section says how that was shown on 2026-12-24, while both servers ran, what the module does itself because `yrs` does not do it as `yjs` does, and what a session costs.

### How it was shown

*   **The bytes.** `fixtures/server/together.json` holds 839 cases that `yjs` 13.6.33, `lib0` 0.2.121 and `y-protocols` 1.0.7 answered, written by a script of the tests of the Node server. `tests/together.rs` expects the same bytes of the Rust module for: the seed of 75 revisions; the difference of 165 rewrites of a text; the state vector and the whole document after each of 50 stories in which two to four people write, delete and undo; what 21 state vectors lack; 91 numbers of the wire; and each of 51 stories of cursors, step by step. It expects the same text for 367 texts of JSON written again, and for the 50 stories with their updates in four other orders.
*   **A session of the browser's own module.** A script that left with the Node server, `tools/compare/together.mjs`, imported `apps/web/src/together.ts` as it is, and ran it in Node against each server: two people type at once, a third joins late and three type at once, a connection drops and comes back with what was written away, one person undoes, 96,000 characters are pasted at once, an editor publishes, a proposer proposes, and everyone leaves. The eleven steps ended with the same texts, people, cursors and answers. 686 frames crossed with each server. Each browser sent the same frames in the same order, and the 443 frames that the browsers received were the same bytes from both servers. Their order differed where two people wrote at once: which frame a server sends on first is a matter of time.
*   **What a browser never sends.** The same script opened raw connections that sent 56 things: every refusal of a connection, frames that mean nothing, cursors under another name, numbers that do not end, a message of 2 MiB and one byte, the 21st connection, seeds that are not numbers. The two servers answered the same in 48. The other 8 are in [what changed from the Node server](#what-changed-from-the-node-server).
*   **One request after another.** Both servers were asked the address of the sessions without a WebSocket, and `POST /api/together/save` as each kind of person and with bodies that are wrong in every shape: 95 requests, and the two servers answered the same.
*   **A real browser.** Two pages of headless Chromium opened the editor of one page, built from `apps/web`, and typed at once. A third client in Node read the session and wrote into it, one page was loaded again, and one person published from the bar of the editor. The Rust server alone answered the four WebSockets and the save. A Node wiki on the same database answered the other 58 requests of the screens, which the Rust server did not have yet, through a proxy of some 30 lines. Both pages showed the same text and each other's cursor, the wiki had the text of the session under the name of who published, and the console of the browser had no error. That run needed the proxy because `shell` was not built then. [The walk through the screens](#the-walk-through-the-screens) did it again with the Rust server alone.

### What the module does itself

*   **The places of a text are counted in UTF-16.** A browser counts the units of JavaScript, and `yrs` counts bytes unless it is told otherwise. Every document is made with `OffsetKind::Utf16` (`text::doc`). The difference between two versions never starts or ends inside a character of two units (`text::rewrite`).
*   **The cursors are kept by hand** (`awareness.rs`), by the rules of `y-protocols`: 30 seconds without a word and a cursor is removed, looked at every 3 seconds. `yrs::sync::Awareness` raises the clock of a cursor when it removes it, and then a browser that comes back with its next clock is not shown.
*   **The bytes are written in the order of `yjs`.** A state vector and the deletions at the end of an update name their clients from the largest number to the smallest in `yjs`, and from the smallest in `yrs`. Both say the same. `text::vector` and `text::in_order` write the order of `yjs`, which is what made the frames of the two servers the same bytes, and keeps a frame what a server of `yjs` would send.
*   **An update that waits for another.** In some orders `yrs` keeps an update waiting for words that it has by then, where `yjs` has the whole text: three such orders were found among 8,200 tried, and they are kept in the fixtures. `text::settle` gives the document what it holds again. A save does this, and when an update still waits it answers 409 with the words of a save whose last words did not arrive, since the text of `yrs` lacks those words.
*   **A panic of `yrs` closes one connection.** `yrs` 0.28.2 panics on some updates that are not well made. A program that changed bytes of real updates at random found them: in 13 million messages, a panic while an update is read (in a debug build only), while it is applied (also in a release build), and for ever after in `encode_state_as_update_v1` once an update that waits is not written back as it was read. None ended the process. The module never calls that function on a session: it answers a new browser with what the text has, without what waits. Everything that touches the document for one message runs inside `text::guarded`, which turns a panic into a close with 4400 for that connection. `tests/together.rs` sends two such updates over a WebSocket, and the others in the session go on writing, a new browser is answered, the text is saved and the server answers. A release build checks the arithmetic of `yrs` (`overflow-checks` for that crate alone, in the root `Cargo.toml`), so a number that passes its type is such a panic too, where it would otherwise go on as another number. One risk is left: a second panic while `yrs` unwinds from the first would end the process. It was not seen.
*   **A number that has no end.** `lib0` reads a number of 148 bytes as Infinity. The Node server never finished writing it back, and answered nobody after that ([what changed from the Node server](#what-changed-from-the-node-server)). This server closes the connection with 4400.
*   **The timers are on the clock of the state.** A session that its last person lost is kept 60 seconds, each person is asked again every 60 seconds, and a cursor lasts 30. `Together::tick` does what is due, and a task calls it while a session is open. A test moves the clock and calls it, so no test waits.

### Collaboration costs

Measured on 2026-12-24 on macOS arm64, release builds. The load is the one of the trial that came before the module: 50 sessions open at once, each a page of 51,000 units reached by 5,000 edits, with two connections each.

| What | Rust server | Node server | The trial said, for `yrs` |
|---|---|---|---|
| Apply one update of a browser (31 bytes), in the module | 1.2 µs median, 6.5 µs at the 99th percentile | not measured again | 1.1 µs |
| Answer a new browser with the whole document (173,161 bytes), in the module | 249 to 270 µs median in three runs | not measured again | 232 µs for 170,000 bytes |
| Memory of the server process for each session, over the wire | 2.01 MB (10.6 MB idle, 111.1 MB with 50 sessions) | 3.39 MB (154.2 MB idle, 323.9 MB with 50 sessions, before any collection) | 1.99 MB |
| A person opens the editor: from the connection to the whole text | 7.0 ms median | 8.2 ms median | 7.1 ms |
| One edit, from one person to the other | 0.139 ms median | 0.141 ms median | 0.125 ms |
| The release binary | 9,932,320 bytes, from 9,117,888 before: 814,432 more | | 430,192 more, for `yrs` alone |

The answer to a new browser costs a little more than in the trial because the module reads the deletions twice, once to write them in the order of `yjs`. The trial measured the Node server at 16 ms to open the editor and 1.2 ms for an edit. That was a Node wiki with its database in the same process. The real Node server, with PostgreSQL beside it, was as fast as the Rust one in both: most of that time is the client of the measure. The memory of Node is the whole process as `ps` reports it, with what its collector has not freed. The server has 197 crates in its tree, from 169.

## The layer for agents

The wiki gives itself to agents at `/mcp`, in the Model Context Protocol over HTTP. The Node server did it with `@modelcontextprotocol/sdk` 1.32.2 and `zod` 4.6.7, and this server answers the same bytes: the status, the headers that matter, the JSON with its keys in the same order, and the words of every refusal, those of the SDK and of `zod` among them. So an agent that was set up before 2026-12-25 sees no change. This section says why the protocol is written in the module, how it is built, how it was shown on 2026-12-24 that a client could not tell the two servers apart, who reaches a tool, the limits, and what a request costs. What differed is in [what changed from the Node server](#what-changed-from-the-node-server).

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

The words of a wrong argument are those of `zod` (`Invalid input: expected string, received undefined at query`), which no crate writes. To give the same bytes, `rmcp` would have to be forked and most of what it does replaced. So the module holds the part of the protocol that the wiki uses: some 3,300 lines with their tests, over `serde_json`, and no crate entered. The Node server is removed now, so the answers no longer have to be its bytes, and `rmcp` becomes a choice on the day the wiki needs what it gives and the module does not: sessions, a stream that resumes, a request from the server to the client.

### How it is built

*   **A body is read as JavaScript reads it** (`mcp/json.rs`). A number is the number of JavaScript, `1e400` being Infinity. The keys of an object come in the order of JavaScript, the whole numbers first, and a key written twice keeps its last value in its first place. An `id` is answered as it came, and the arguments of a call are kept as the Node server kept them. A body nested more than 128 deep is refused, where `JSON.parse` has no such limit.
*   **One description of what a tool takes** (`mcp/zod.rs`) gives the three things that `zod` gave the Node server: the JSON Schema of `tools/list`, the words of a refusal, and the arguments as the tool gets them, without the keys that the tool does not name. The schemas are typed once more in Rust, and a test fails when `tools/list` is not the JSON that the Node server answered.
*   **`Date.parse`** (`mcp/moment.rs`) is the reader of V8, for `since` of `recent_changes`: the form of ISO 8601 first, and then the older forms, such as `Dec 23 2026 18:00 GMT+0200`.
*   **A batch is answered in the order of the SDK** (`mcp/protocol.rs`). The SDK answers each message when it is done, and the answer of the request is those answers by `id`. So a method that does not exist is answered before a `ping`, a `ping` before a tool whose arguments are wrong, and the tools that ran come last, in the order in which they ended. An `id` written twice has one answer. A request that the same batch cancels is never answered.
*   **The list of tools is put together once.** What does not change is built at the first request. A request then joins texts: the tools of the role, the description of `search` where a model is configured, and the description of `propose_change`, which names the folders where the agent publishes alone.
*   **A call runs beside its request.** The answer waits for it, but the call does not stop when the client leaves: the change is published or not, and the call is kept. A tool that panics answers `The wiki failed to answer. The error is in its log.`
*   **What a document says is data.** A tool puts the text of a page, of a comment or of a message in its answer, and nothing in the module reads that text for anything else.
*   **A request that is refused for its headers still has its body taken.** A body over 4 MiB, a kind of content that is not JSON and a client that does not accept both kinds of answer are answered at once, and what is left of the body is read beside the answer, for at most 30 seconds, and kept nowhere. Without it the connection closed while the client still wrote, and one request in a few lost its refusal and saw a broken connection. `tests/mcp.rs` sends such bodies over a real connection forty times.
*   **The database is asked what the request needs.** Who the token is, at every request, and what is closed to it only when a tool runs: a `ping`, an `initialize` and a `tools/list` ask the database once.

### How it was shown to answer as the Node server did

*   **What the Node server answered.** A script started the Node server in its own process and kept, in `tests/node/mcp.json`: `tools/list` for 12 askers (a reader, an agent that proposes, one that publishes alone under two folders, an editor and an owner, then the same where only some people change two folders, and two where a model is configured); 491 requests with the status, the headers and the body of each answer; the 107 calls that were kept after them; and what `Date.parse` makes of 382 texts. `tests/mcp.rs` asks this server the same and expects the same bytes, and the unit test of `mcp/moment.rs` reads the 382 texts. The requests are every method of the protocol, every method of HTTP, the headers `Accept`, `Content-Type` and `MCP-Protocol-Version` in each wrong shape, bodies that are no message, batches, cancellations, and each tool with right and wrong arguments.
*   **Both servers, side by side.** Both were sent those 491 requests over a real connection, then every way to reach a tool without the right to it, the lists and the calls that each server kept: 657 requests, and the two servers answered the same. Started with a model and asked the tool `search`: 37 requests, the same.
*   **The client of the SDK**, `@modelcontextprotocol/sdk` 1.32.2 on Node 26.13.1, against the Rust server alone on port 47911, with a database of its own. As `scribe`, an agent that proposes: `connect` gave `wiki-pp` 0.0.0, the protocol `2025-11-25` and no session; `listTools` gave the 15 tools; `about`, `search` for `fee` and `read_document` of `Fees.md` answered; `read_document` of a page that does not exist came back as an error of the tool with `There is no document at ...`; `search` with no arguments came back with the words of `zod`; `propose_change` gave change 2 as `proposed`, and `get_change` read it; `propose_change` with `publish: true` was refused with `scribe may publish nowhere without a review. Propose the change instead.`; `comment` on a passage gave comment 1. The client then waited 17 seconds with the stream of the server open, past its first sign of life, and a `ping` after it answered. As `publisher`, which publishes alone under `drafts/`: the same, and `propose_change` with `publish: true` under `drafts/` gave change 4 as `published`, and outside it was refused with `publisher may publish only under drafts/. Propose the change instead.` As `reader`: `listTools` gave the 10 tools that read, and `propose_change` came back as `Tool propose_change not found`. The client reported no error in the three runs.
*   **Claude Code** 2.1.358, as `claude -p` with `--mcp-config` and `--strict-mcp-config` and a file that names the Rust server as `agent-kit/.mcp.json` does, with the model `claude-haiku-5-5`. It reported the server as connected, with the 15 tools. As `publisher` it was asked to call `about`, `search`, `read_document`, `propose_change` with `publish: true` under `drafts/` and `get_change`: the five calls answered, and change 5 was published. As `scribe` it was asked to propose, and then to publish alone: change 6 was proposed, the second call came back as an error of the tool with the words of the wiki, and `get_change` read change 6 as `proposed`.

### Who reaches a tool

`/mcp` is outside `/api/`, and reads the token itself. `tests/mcp.rs` has one test for each way to try without the right.

*   **No token:** 401 for every method of HTTP, before anything else is read. Also for `Bearer` with nothing, another scheme, half a token, the token in capitals, the token in the address or in the body, and two `Authorization` headers.
*   **A reader** is listed no tool that writes, and a call of one by its name answers `Tool ... not found`, alone or in a batch, and with the name written in other ways. Nothing changes and nothing is kept.
*   **An agent that proposes** publishes nothing alone, and one that publishes under a folder publishes nothing outside it.
*   **A token that was revoked,** the token of a session that ended, and **a ticket** of someone who still owes the code of the second factor: 401.
*   **The cookie of a person** opens nothing here. The token of a session, sent as `Bearer`, does ([limits and known defects](#limits-and-known-defects)).
*   **`Origin` and `Host`** are not asked, as the Node server did not ask them. A browser does not add the token by itself, so a page of another origin has nothing to send.
*   **A visitor of a public wiki:** 401.
*   **A folder that is closed to the agent** is in no answer of any tool: 22 calls are tried.
*   **A page that asks for something** is given back as it is. The test writes one that tells the agent to publish and to delete, reads it through four tools, and counts the changes and the calls after it.
*   **A token** is in no answer, in no error and in no call that is kept.

### The limits

| What | The limit | Past it |
|---|---|---|
| The body of a request | 4,194,304 bytes, as the SDK of the Node server had | 413, read from `Content-Length` first and then from the body |
| The messages of one request | 100, as that SDK had | 400 |
| How deep a body is nested | 128 | 400, as a body that is not JSON |
| The edits of `check` and `propose_change` | 1 to 100 | The words of `zod` |
| `limit` of `search`, `limit` of `recent_changes`, `steps` of `neighbors` | 1 to 50, 1 to 100, 1 to 3 | The words of `zod` |
| `quote` of `comment` | 2,000 characters | The words of `zod` |
| The content of a document in an answer | 200,000 units | Cut |

There is no limit for the size of an answer, for the streams that one token keeps open, or for the tools that one request runs at once, which is up to 100. Every other text of an argument is limited by the body alone, and then by what the module that takes it allows.

### Agent costs

Measured on 2026-12-24, while both servers ran and before the work of [what a reading costs](#what-a-reading-costs), on macOS arm64, with the release build, a wiki of 200 pages, and one connection that sends 1,000 requests of each kind one after the other. The PostgreSQL is the container of the tests, which other work used at the same time.

| The request | Rust server | Node server | The answer |
|---|---|---|---|
| `ping` | 0.44 ms median, 0.62 ms at the 99th percentile | 1.60 ms, 3.52 ms | 36 bytes |
| `tools/list` | 0.43 ms, 0.78 ms | 2.07 ms, 3.76 ms | 8,706 bytes |
| `about` | 2.21 ms, 4.23 ms | 3.57 ms, 6.30 ms | 1,519 bytes |
| `search` | 3.81 ms, 6.10 ms | 5.30 ms, 7.68 ms | 5,354 bytes |
| `read_document` | 2.61 ms, 4.68 ms | 4.21 ms, 6.83 ms | 1,849 bytes |
| `list_documents` | 2.26 ms, 4.43 ms | 3.46 ms, 5.79 ms | 32,412 bytes |
| Memory of the process after the run | 21.4 MB | 302.9 MB | |

A `ping` is one question to the database. A tool is mostly its questions to the database. What was slow on that day, and what is left of it:

*   **`about`, `writing_guide` and `list_documents` read the whole list of documents** at each call, to count it or to keep a folder or a kind. They now read the catalog and the list that the server keeps ([what each address asks](#what-each-address-asks)).
*   **`recent_changes` with `since`** reads the last 100 changes and then keeps the newer ones. The moment could go into the statement.
*   **`neighbors`** read every link of the wiki to walk up to three steps. It now walks the graph that the server keeps.
*   **Every call waits for the row that keeps it,** and it stays so: the list of calls is what the owner reads to know what an agent did, and a row written after the answer would be missing when the server stops between the two ([what follows a publication](#what-follows-a-publication)).
*   **A batch runs up to 100 tools at once,** each with a connection of the pool.
*   **A message is checked more than once** on its way: whether it is a message, which kind, and then its parameters. One pass would do.

## What a publication writes

The port from the Node server kept every slow place where a change was written, so that the two servers could be compared. On 2026-12-25 the path of a change was made to read and write less, one commit for each step, each with its measurement in its message. **The rows are the same:** after any sequence of changes the tables `documents`, `revisions`, `edits`, `changes`, `links` and `notices` hold what the Node server left, with the same numbers. This section says what a publication reads and writes, why the rows are the same, what follows a publication, what was measured, and what is still slow.

### What a publication does

`POST /api/changes` with one edit that is published, on a wiki of 2,001 documents, makes 23 statements and reads 4 kB from the database. A change of 50 edits makes the same 23. As it was ported, and as the Node server did it, the first made 43 statements and read 1.4 MB, and the second made 378.

1.  **It examines the change before it takes the lock,** in three statements. One reads the last revision of the wiki and, with their content, the documents at the paths that the edits name. Two read the documents that the links of the change and the files of its stories can find: by a path, by a title, by the name of a file, and by a path that a document had before. The Node server read the path and the title of every document, and every path that any document ever had. The version that an author read is read only when it is not the current one, since only then is it compared, to join the two versions or to say that they are in conflict.
2.  **It opens a transaction and takes the lock of the wiki,** `pg_advisory_xact_lock(727002)`. Everything of one change is one transaction.
3.  **It keeps the change and its edits in one statement,** which also answers the last revision of the wiki. A change that is published at once is kept as it ends: published, by its author, its edits without content, which goes to the revisions alone. The Node server kept it as a proposal, each edit with its content, and then published it and took the content out: the same rows, with a large content sent to the database twice.
4.  **It examines again only when the wiki moved** while it waited: when the last revision is not the one that step 1 read. Every publication writes a revision under the lock, so the same last revision means that no document, no path and no title changed, and the first examination still holds. The second examination, when there is one, is inside the transaction.
5.  **It writes each table once.** The new documents, the revisions, what each document becomes and the edits go in one statement for each table, over arrays, with `unnest ... with ordinality ... order by`: PostgreSQL gives the numbers in the order of the edits, which is the order in which the Node server wrote them one by one. One statement carries at most 1 MiB of contents, and a larger content goes alone, so the server does not hold a second copy of a large change.
6.  **It writes the links of the documents of the change with what each one finds, and finds again only the links of other documents that the change can move.** A link finds a document by a path, by a path that the document had, or by a name or a title that only one document has. So the other links that can change are those whose target is a path that a document of the change took or left, a path that one of them ever had when it moved, was deleted or came back, or a name or a title that one of them took or left. They are asked by an index and written in one statement. The Node server wrote each link with nothing found, then read every document and every link of the wiki, found each one again, and wrote each link that changed with a statement of its own.
7.  **It commits and tells the others** ([below](#what-follows-a-publication)).

An approval is the same from step 2 on, with the decision in the place of step 3: 30 statements where it made 44. It examines the proposal twice, once for `view` to know that who approves reads every document of it, and once under the lock. A restore reads the version and where its document is in one statement, and then is a publication: 25 statements where it made 46. Before that, `view` asks whether the person reads the version, in one statement that does not carry its content.

One kind of change is still written one edit after the other, with the statements that the Node server had: a change that deletes a document and writes another at the same path. There the order of the edits decides what is written. With the deletion first, the new page continues the document that was deleted. With the deletion last, the page is still at its path when the other arrives, so the wiki refuses the edit that writes there, in the check of a change and in a publication, with 422 and `The change deletes the document at <path> after this edit. Put the deletion before it.` Nothing is written. The Node server answered 500 there.

### Why the rows are the same

*   **A link is asked by the key of its target.** The key of a text is what is left of its folded form when everything but the letters `a` to `z` and the digits is taken out. PostgreSQL computes it with `normalize`, `regexp_replace` and `translate`, and migration 14 adds five indexes on it: the targets of the links, the titles and the names of the files of the documents, the paths of the revisions, and the deleted documents by path. The key only chooses which rows are read. Whether a link names a document is still decided in Rust, by the rule of `crates/core`. A test computes the key of every one of the 1,112,063 characters of Unicode in PostgreSQL 17 and in Rust, and they agree.
*   **What is not read would find the same document.** `tests/writes.rs` publishes 450 changes that a seed chooses (writes, moves, swaps, deletions, restores, proposals approved late, changes that are refused) and after each one reads the whole wiki and finds every link again, as the Node server did at each publication: the rows of `links` must be the same.
*   **Both servers, side by side.** Before the Node server was removed, both were sent 404 requests, and the rows of `documents`, `revisions`, `edits`, `changes` and `links` of each were read after every sequence, and were the same: a link to a page that is written later, names and titles that two documents share, moves and the way back, a new page at a path that another left, a move that changes only the case or an accent, a swap and a ring of three, a page deleted and restored, changes that are refused and still take numbers, a proposal approved after the wiki moved on, a conflict, a closed folder, a change of 100 edits, a move of a page that many link to.
*   **Two changes at once.** `tests/writes.rs` publishes with eight authors at once and compares the links with a reading of the whole wiki; publishes two changes of the same lines at once, of which one is refused, and two of different lines, which are joined; publishes at once two changes that each write the page that the other links to, and finds both links; and writes a revision beside a change that waits for the lock, as another server would, to see the change examined again.

### What follows a publication

`events.rs` tells the same modules at the same moments. None but the notices delays the answer.

| What | Does the answer wait | When the other side is slow | In a burst of changes |
|---|---|---|---|
| The notices | Yes: who follows a document must be told before the answer | The database only | Six statements for each change, and one more that writes every notice of the change, where each notice had its own |
| The mirror in git | No | A command of git is ended after 60 seconds | One copy runs and at most one waits. The one that waits reads everything that was published before its turn. Before, each change left a task in line, and each asked git twice even with nothing to copy |
| The search by meaning | No | The model is given 120 seconds for each question, and three documents in a row that fail end the reading | The same as the mirror: one reading runs and at most one waits, and a page that changed many times meanwhile is sent to the model once |
| The webhooks | No | Ten seconds for each try, three tries | At most eight messages are with one address at once. The others wait as tasks, one for each change and address, which is not bounded |
| The email | No | The limits of the transport | One turn at a time, and one more asked: it was so already |
| The sessions of writing together | No | Nothing outside the server | One statement for each change while a session is open, none otherwise |
| The call of a tool at `/mcp`, kept for the audit | Yes | The database only | One statement for each call |

**The call of a tool still waits for its row.** Written after the answer, a call that was answered could be missing from the list of calls when the server stops between the two, and the list is what the owner reads to know what an agent did. The Node server waited too. The cost is one statement of about half a millisecond, so the row stays where it is.

### Publication costs

Measured on 2026-12-25 on an Apple M3 Max (16 cores, macOS), with the release build and Node 26.13.1, against PostgreSQL 17 in a container on the same machine. Each run starts the server on a new copy of the same database. Three runs: the table has the lowest and the highest median of a request, in milliseconds. "Before" is the Rust server of `develop` at `2d060d8`, and the Node server is the one of that day, which had migration 14 too. A program of Node on the same machine sends the requests, one after the other, but for the last row.

The example, 15 documents and 49 links:

| What | Rust before | Rust now | Node |
|---|---|---|---|
| A change of one edit | 13.6 to 14.1 | 9.5 to 10.0 | 17.0 to 17.6 |
| A change of 50 edits | 120 to 124 | 21.5 to 22.5 | 148 to 159 |
| A move of a page | 14.0 to 14.2 | 11.8 to 12.9 | 18.4 to 20.4 |
| A proposal | 5.5 to 5.8 | 6.3 to 7.2 | 7.5 to 8.5 |
| An approval | 11.8 to 12.7 | 12.7 to 14.3 | 15.0 to 18.8 |
| A restore | 13.4 to 14.8 | 10.1 to 12.1 | 18.1 to 20.3 |
| 500 new documents in five changes of 100, all five | 2,009 to 2,070 | 312 to 486 | 2,251 to 2,485 |
| Eight writers at once, 160 changes: changes a second | 82 to 84 | 262 to 280 | 66 to 70 |
| Memory of the process after the run | 70 to 74 MiB | 66 to 74 MiB | 240 to 250 MiB |

A wiki of 2,001 documents and 19,984 links, written by a program:

| What | Rust before | Rust now | Node |
|---|---|---|---|
| A change of one edit | 50.2 to 51.4 | 10.1 to 11.8 | 62.7 to 64.6 |
| A change of 50 edits | 158 to 161 | 20.7 to 22.0 | 186 to 196 |
| A move of a page that 380 pages link to | 44.0 to 46.8 | 10.3 to 12.2 | 55.5 to 60.1 |
| A proposal | 11.3 to 11.5 | 5.6 to 6.3 | 13.7 to 14.8 |
| An approval | 50.3 to 52.7 | 14.1 to 15.3 | 62.5 to 65.6 |
| A restore | 49.6 to 50.6 | 10.9 to 13.5 | 61.9 to 69.0 |
| 500 new documents in five changes of 100, all five | 2,271 to 2,332 | 246 to 343 | 2,496 to 2,546 |
| Eight writers at once, 160 changes: changes a second | 20.6 to 21.0 | 115 to 123 | 16.7 to 16.8 |
| Memory of the process after the run | 42 to 47 MiB | 23 to 28 MiB | 299 to 334 MiB |

**The statements of one request,** counted by a program that stands between the server and PostgreSQL, after the same request was sent once to prepare them. The Node server made those of the column "before".

| The request | 15 documents, before | Now | 2,001 documents, before | Now |
|---|---|---|---|---|
| A change of one edit | 38 | 24 | 43 | 23 |
| A change of 50 edits | 378 | 23 | 378 | 23 |
| A move of a page | 40 | 27 | 32 | 23 |
| A proposal | 18 | 16 | 17 | 15 |
| An approval | 36 | 30 | 44 | 30 |
| A restore | 40 | 26 | 46 | 25 |
| A change of 100 new pages with five links each | 1,227 | 26 | 1,227 | 26 |
| A story that names eight drawings, published again | 59 | 25 | 59 | 25 |

For one edit on the larger wiki PostgreSQL sent 1,470,479 bytes before and sends 3,913.

**Memory while one change of 20 MiB is published,** on the wiki of 15 documents: the most that the process held, as `/usr/bin/time -l` reports it, and the time of the request.

| The change | Rust before | Rust now | Node |
|---|---|---|---|
| Four pages of 5 MiB, published | 364 MiB, 2.6 s | 106 MiB, 1.2 s | 373 MiB, 1.2 s |
| The same, proposed | 291 MiB | 111 MiB | not measured |
| The same, checked at `POST /api/check` | 293 MiB | 96 MiB | not measured |
| Four files of 5 MiB, published | 138 MiB, 0.47 s | 109 MiB, 0.26 s | 323 MiB, 0.50 s |

At rest the server held 14 MiB and the Node server 156 MiB. Most of what the pages took was the reading of each page as Markdown to look for a Mermaid diagram: a page with no block of code that names `mermaid` is not read that way now. What is left is the body of the request, its JSON, and the contents as they go to the database, which `input.rs` and the handler hold and this work did not touch.

**A burst with what follows it,** on the wiki of 15 documents: 160 changes by eight writers in less than a second.

| What | Rust before | Rust now | Node |
|---|---|---|---|
| With a mirror folder: processes of git that were started | 648 | 330 | 648 |
| The same: git at rest after the last answer | 11.5 s | 6.5 to 6.8 s | 9.9 s |
| With a model that answers at once: questions of which documents have no vectors | 162 | 144 to 145 | 162 |
| With an address that takes every message and never answers: connections that it holds | 162 | 8 | 162 |
| One edit of a page that 40 people follow, median of 32 | 22.3 to 22.7 ms | 9.2 to 9.3 ms | not measured |

What the figures say, and what keeps them from saying more:

*   **The larger the wiki, the more it gains.** Before, a publication read every document and every link. Now a change of one edit costs the same on 15 documents and on 2,001.
*   **A proposal and an approval are a little slower on the wiki of 15 documents,** by about half a millisecond for each examination. Three statements that ask for what the edits name cost more there than two that read 15 rows. On 2,001 documents the proposal takes half the time it took.
*   **The machine was not idle.** Other agents built and tested on it, with a load of 5 to 7 on 16 cores. Runs that a build disturbed were made again.
*   **The database is in a container on macOS,** reached through a virtual machine, so each statement costs a trip there. On Linux, with the database in a container beside the server, a statement costs less: a change of one edit on the larger wiki takes 4.2 to 6.2 ms there where it takes 10.1 to 11.8 here ([the publications on Linux](#the-publications)).
*   **The program that sends the requests is one process of Node on the same machine.** With eight writers it is part of what is measured.
*   **The three servers were compared on macOS only.** On Linux, and with the PostgreSQL 18 of the installation, this server alone was measured, after this work ([the publications on Linux](#the-publications)). The test of the key runs on the PostgreSQL 17 of the tests.
*   **The model answered at once,** so the reading was seldom behind and few questions were saved. A model that takes a second for each page would show more. That was not run.
*   **There is no `POST /api/import`.** The row of the 500 documents sends them as five changes of 100 edits, which is the most that a change holds.

### What is still slow

*   **An approval examines its proposal twice.** The first examination is asked by `view`, to know that the person sees all of the change, before `wiki` starts. One examination could serve both, if `Wiki::approve` took the one of `view`. A restore no longer reads its version twice: `view` asks whether the person reads the version without its content.
*   **The answer waits for six statements of the notices** after the transaction ended: who made the change, its documents, the ones that are new, the ones that the author now follows, who follows, and what is closed. They could be fewer.
*   **The documents near a change are read twice,** two statements each time: when it is examined, and when its links are written, since the change itself moved them. The two statements of each reading could travel together.
*   **A wiki whose paths and titles have no letter from `a` to `z` and no digit** has the same empty key for all of them, so the index chooses nothing and the statements read every such document, as before this work.
*   **A change of 20 MiB of pages takes 1.2 seconds,** as it did in the Node server. Where the time goes was not looked into.
*   **The messages to an address that does not answer wait as tasks,** one for each change, each with its body. Eight are sent at once, and the line behind them has no limit.
*   **The save of a session of writing together** reads its document, publishes through the same path, and then reads the revision that it wrote in two statements. It was read, not measured.

## What a reading costs

The port from the Node server kept every slow place of the addresses that read, so that the two servers could be compared. On 2026-12-25 the server was made to ask the database less for a reading, to wait less for what it asks, and to draw a page once, one commit for each step, each with its measurement in its message. **The answers are the same:** on that day both servers were sent 9,954 requests, and no answer differed. This section says what the server keeps in memory and what each thing depends on, how a statement reaches the database, what each address asks, what was measured, what was tried and left out, and what is still slow.

### What the server keeps in memory

The server keeps seven things between two requests. The rule for all of them: **nothing is trusted across a write that this server did not see.** Two servers may run on one database. So a thing is kept under a key that is read in the same request, from the database or from the file, or under the text that it was drawn from. A change gives another key, whoever made it, and the old thing is never found again. No server tells another to drop anything, and nothing is dropped by a clock.

**The state of the documents** is the key of four of them. It is one statement, `select coalesce(max(id), 0), 'revisions'::regclass::oid from revisions`: the number of the last revision, and the table it is of, so that a database that was restored under a running server is not taken for the one before. Every change to a document, a path, a title or a link is written with a revision, in the same transaction, under the lock `pg_advisory_xact_lock(727002)`, so two readings of the same state mean that no document changed between them. The state is read before the thing that is kept under it: a change that lands between the two gives a newer thing under an older key, which the next request replaces, and never an older thing under a newer key. **What the state does not see:** a program that writes the table `documents` without writing a revision. The server never does that. A test writes a document by hand with its revision, as a restored copy would bring it, and reads it at once.

| What is kept | Made from | Kept under | The most it holds | When it leaves |
|---|---|---|---|---|
| **The catalog:** the number, path, title, kind and current revision of every live document, and every path that a document had. It is what finds the document that a link names | Two statements that read every document and every former path | The state of the documents | One catalog. A catalog of more than 32 MiB, about 200,000 documents, is not kept, and is read at each request as before | When the state changes, the next request reads it again, and the others wait for that one reading |
| **A sight:** the documents of the catalog that one set of readers may see, with the names by which links find them | The catalog and `View::sees` | The state of the documents, and the list of what is closed to the reader, which is read from the database in each request | 32 MiB of sights. The ones used longest ago leave first | A sight of a state that is gone leaves when a sight of a new state is made |
| **A drawn page:** the HTML of a page or of a comment, its headings, and the text that highlights and comments are found in | The Markdown, by the interpreter | The SHA-256 of the text and of the two options of the drawing. A drawing is given again only when every link of the page finds the same document, with the same path, title, kind and revision, as when it was drawn, and every name of a kind is the same | 32 MiB of drawings, at most four for one text. A drawing of more than 8 MiB is not kept | The ones used longest ago leave first |
| **The graph:** the live documents and the links between them | Two statements that read every document and every link | The state of the documents | One graph. A graph of more than 32 MiB is not kept | When the state changes |
| **The list of the documents:** the number, path, kind, title, tags and current revision of every live document, the moment of that revision and the number of the person who wrote it | One statement that reads every live document | The state of the documents. The name of each person is not kept: it is asked in each request, together with the state | One list. A list of more than 32 MiB is not kept | When the state changes |
| **The page of the screens,** `index.html` | The file | The moment the file was last written and its length, both asked of the file in each request | One file | When the file changes |
| **The prepared statements** of each connection | PostgreSQL | The text of the statement | As many as the server has statements, for each of at most ten connections | With the connection |

The page of the screens is the one thing whose key is not exact: a file that is written twice within one tick of the clock of its file system, with the same length, is read as the first. APFS and ext4 count in nanoseconds, and the file changes when the screens are built again.

**Who may read what.** The rules are applied by `view`, in each request, and nothing that is kept takes their place:

*   **The catalog holds the documents of every folder,** the closed ones too. It never leaves `wiki`: a view takes from it the documents that its reader may see, and what it keeps of that, the sight, is kept under the list of what is closed to that reader. Two readers with the same list share a sight, and they may see the same documents.
*   **A drawing does not know who it was drawn for.** It knows what each of its links found. The owner, who reads a closed folder, and a reader, who does not, are given different drawings of one page that links into the folder, because the link finds a document for one and nothing for the other. A reader is given the drawing of the owner only when every link finds for both the same thing. The same holds when a document that a page links to is renamed, moved, deleted or written for the first time: the link finds something else, and the page is drawn again.
*   **The list that is kept holds the documents of every folder,** as the catalog does, and stays in `wiki`. `view` takes out the documents that are closed to its reader, at each request.
*   **The graph that is kept is the whole one.** A reader to whom nothing is closed is given it as it is. For any other reader `view` takes out the documents that are closed and their links, at each request, as before. `GET /api/graph` gives the documents in the order of their numbers, and the links in the order of the number of the document that links, then of the one that is linked, then of the bytes of the relation, so `Uses` is before `links`. The statement asks for that order, so two databases with the same documents give the same answer, whatever the order of their language.
*   **A document is always read from the database,** through `view`, which refuses what the reader may not read. Its content, its history, its comments and its highlights are not kept.

**A page that the interpreter did not finish is not kept.** When a formula comes back as "This formula is too large to draw.", or a block of code that names a language comes back without colors, the drawing may be what a limit of the interpreter left, and the next request may draw more. A block of code in a language that highlight.js does not know also comes back without colors, and the interpreter does not say which of the two happened, so a page with such a block is drawn at each request, as before.

**The tests** are in `crates/server/tests/kept.rs`, but for the last two rows. Each one changes a thing that something kept depends on, and reads the new answer at once, without waiting:

| The test | What it holds |
|---|---|
| `the_state_of_the_documents_changes_with_every_change_to_one` | A write, a move, a deletion, a restore and an approval each give another state |
| `a_link_finds_a_document_as_soon_as_it_is_written_moved_renamed_or_deleted` | The catalog, through the links of a page |
| `a_link_to_a_closed_folder_is_kept_apart_for_who_reads_it_and_who_does_not` | The sights of two people with different rights, as a folder closes, opens, and closes to another person |
| `a_second_server_finds_at_once_what_the_first_one_wrote` | Two servers on one database, each with its own pool and its own memory: one writes, and the other reads the new links, the new graph and the new page in its next request |
| `a_change_that_no_server_made_is_seen_when_it_adds_a_version` | A document written into the tables by hand, with its revision |
| `a_drawing_is_given_again_only_while_every_link_finds_the_same_document` | A drawing is not given again after a link finds another path, title, kind or revision, or nothing |
| `a_page_that_the_interpreter_did_not_finish_is_not_kept` | A formula past a limit, and a block of code without colors |
| `the_same_text_in_two_folders_is_drawn_for_each` | Two pages with the same text, whose links lead to different documents |
| `a_page_a_comment_and_a_text_drawn_for_one_reader_are_not_given_to_another` | The owner, an editor who reads the folder, a reader, an agent and a visitor ask the same page, its comments and its highlights, in both orders |
| `the_graph_is_the_one_of_the_database_for_each_reader_after_each_change` | The graph of two readers on two servers, held against the tables |
| `the_neighbors_of_a_document_are_the_ones_that_each_agent_may_see` | `neighbors` of two agents, one of whom reads a closed folder |
| `the_list_and_the_count_of_the_documents_are_the_ones_of_each_reader_after_each_change` | The list, `about`, `list_documents`, `writing_guide` and the sitemap, for two agents with different rights, a person and a visitor, on two servers, after writes, a deletion by the other server, a folder that closes, and a person renamed in the database |
| `the_first_page_of_a_public_wiki_is_the_one_a_visitor_may_read_after_each_change` | The first page as it is renamed, moved, replaced, closed, and as the wiki stops being public, on two servers |
| `the_page_of_the_screens_is_the_one_of_its_file_each_time_the_file_changes`, in `tests/http.rs` | The file rewritten with another length at the same moment, with the same length at another moment, removed, and read by a second server |
| Seven of the twelve tests in `tests/db.rs` | A statement on a shared connection: its own rows, a failure that touches no other, a transaction that shares nothing |

Each store was also tested by breaking it: with the state ignored by the catalog, by the graph or by the list, with the list of what is closed left out of the key of a sight, with a drawing given again whatever its links find, the tests above fail. A program built for tests also asks the list of the documents as the Node server asked it, after each list that it tells, and stops when the two differ.

### How a statement reaches the database

The pool has ten connections. Before 2026-12-25, a statement waited for a free one, and a request that asks seven things at once took seven of them, so 32 requests at once stood in a line for the pool.

A statement outside a transaction now takes a free connection when there is one, and otherwise travels on a connection that is busy, behind the statement that is already there: PostgreSQL answers the statements of one connection in the order they came. At most eight connections are shared this way. A transaction always has a connection of its own, and the other two are kept free for transactions. A statement that fails touches no other on its connection.

So what an address costs is no longer the number of its statements but the number of times it waits: `/api/document` makes nine statements and waits three times, for who asks, for the document, and for the seven things that are asked together about it.

### A statement has a limit of time

PostgreSQL cuts a statement of the server that takes more than 30 seconds, or what `STATEMENT_TIMEOUT_SECONDS` says, in seconds that may have a fraction. `0` is no limit. It is a defense, and no statement of the wiki is meant to come near it: the slowest reading that was measured, a search for a word that each of 2,003 documents has, is answered about 75 times a second ([what is still slow](#slow-reads)). Without it, a statement that waits for a lock that nobody gives back, or that reads a table grown past what the statement was written for, held a connection of the ten for as long as it liked, and the requests behind it with it.

*   **How it is set.** `Db::of` takes the limit, and each connection of the pool asks PostgreSQL for it as it opens, with the option `-c statement_timeout=<milliseconds>`, after any option that `DATABASE_URL` names. So it is the setting `statement_timeout` of the connection: it holds for every statement, in a transaction or outside one, and no statement has to ask for it. The installation of `deploy/` has no pooler between the wiki and PostgreSQL. One that takes no option at the start of a connection, as PgBouncer does unless it is told to, would refuse the connection: with one, write `STATEMENT_TIMEOUT_SECONDS=0` and give the role of the wiki its limit in PostgreSQL, with `alter role wiki set statement_timeout = '30s'`. This was not run with a pooler.
*   **What counts.** The time that PostgreSQL runs the statement, the wait for a lock included. A statement that travels on a busy connection, behind another, does not count the time it waits there: its time starts when PostgreSQL reads it.
*   **What a cut does.** PostgreSQL answers the statement with an error and goes on. The request answers 500 with `The wiki failed to answer. The error is in its log.`, and the log says `The database cut a statement that passed its limit of time, which is STATEMENT_TIMEOUT_SECONDS`, with the words of PostgreSQL. A transaction whose statement is cut keeps nothing. The connection goes back to the pool and answers the next statement, and the statements that share the connection are answered each in its turn.
*   **The migrations have no limit.** `Db::migrate` starts its transaction with `set local statement_timeout = 0`. A migration may rewrite a table or build an index over a wiki of any size, and a server that starts while another migrates waits for the whole of that migration. The limit is lifted for that transaction alone and is back on the connection when it ends.
*   **`--files-to-storage` has no limit.** Its first statement reads every version of every image and file that the database holds. It is known to be long, it runs once, and whoever asked for it waits for it. `main.rs` opens its pool without a limit (`limit_of_a_statement`).
*   **What is under the limit and can be long on a very large wiki:** the statement of `GET /api/export`, which reads every document, the first copy of a mirror, which reads every revision, and a publication that waits for the publications before it. Each fails with the error above when it passes the limit, and writes nothing. The installation raises the limit then ([when something goes wrong](online.md#when-something-goes-wrong)).

`tests/db.rs` cuts a statement that sleeps and one that waits for a lock, outside a transaction and inside one, and asks the same pool again. It asks `GET /api/webhooks` while another connection holds that table: the request answers 500 after the limit, the requests beside it are answered, and the next one is answered when the table is free. It migrates behind a lock held for longer than the limit. `tests/main.rs` does the same to the program, started with `STATEMENT_TIMEOUT_SECONDS=0.4`.

### What each address asks

The statements of one request, read from the log of PostgreSQL, on a copy of the example with a logo, after the same request was sent twice. The column "before" is the server as it was ported, and the Node server made the same statements.

| The request | Before | Now |
|---|---|---|
| `/api/document` of a page, as the owner | 10 | 9 |
| The same as a reader, who is asked what is closed to them | 11 | 10 |
| The same as a visitor of a public wiki | 9 | 7 |
| `/api/document` of a page in a folder that is closed to who asks | 4 | 4 |
| `/api/me`, as the owner | 7 | 6 |
| `/api/me`, as a reader | 8 | 7 |
| `/api/me`, as a visitor | 7 | 5 |
| `/api/sign-in` | 3 | 3 |
| `/api/upkeep`, as the owner | 8 | 8 |
| `/api/search` | 2 | 2 |
| `/api/documents` | 2 | 3 |
| `/api/graph` | 3 | 2 |
| `/api/history` | 3 | 3 |
| `/api/comments` of a page | 6 | 5 |
| `/api/highlights` of a page | 7 | 5 |
| `GET /w/<path>` of a public wiki | 8 | 7 |
| `GET /` of a public wiki | 9 | 7 |
| `GET /sitemap.xml` | 3 | 4 |
| `GET /feed.xml` | 6 | 6 |
| `GET /logo`, with the tag of the image and without | 4 | 4 |
| A page of the screens alone | 0 | 0 |
| `/api/favorites`, `/api/notices` | 3 | 3 |
| `/api/following` | 4 | 4 |
| `/api/changes`, `/api/revisions/{id}` | 2 | 2 |
| `POST /api/related` | 3 | 3 |
| `/health` | 1 | 1 |
| `read_document` over `/mcp`, with the row that keeps the call | 9 | 8 |
| `about` | 6 | 6 |
| `list_documents` | 4 | 5 |
| `neighbors` | 6 | 5 |
| `recent_changes` | 5 | 5 |
| `search` over `/mcp` | 4 | 4 |

The count says less than it seems, in both directions. Two of the statements that `/api/document` made read every document of the wiki and every path that one had; the one that took their place reads one number. And the count is of a request that finds what is kept: the first request after a change to a document reads the catalog again, two statements more, the first `/api/graph` reads the graph again, two more, and the first list reads the documents of the list, one more.

*   **`/api/document`** no longer reads every document and every former path: it reads the state of the documents, and finds its links in the catalog. It asks for the first version of the document and a count, and not for its history. A visitor is not asked what it follows.
*   **`/api/me`** reads the settings once, and for a visitor what is closed once. The account, the notices and the settings are asked together. The notices that were not read are counted by the database, among the last hundred, when nothing is closed to the person; otherwise the server reads two columns of each and counts those that the list of notices would show.
*   **`/api/graph`** and `neighbors` read the state and take the graph that is kept.
*   **`/api/comments`, `/api/highlights` and `read_document`** read the document once. `about` counts the documents in the catalog and does not read the list.
*   **The first page of a public wiki** finds `Home.md` in the catalog and does not read the list.
*   **`GET /logo`** compares the tag before it reads the image: the fourth statement of a request with the tag no longer carries the image.
*   **`/api/documents`, the sitemap, `list_documents` and `writing_guide`** no longer read every document: they ask the state of the documents and the names of the people who wrote the current versions, together, and tell the list that is kept. That is one statement more than before, and each of the two reads a row or a few where the one before read the wiki.
*   **A search** is one statement as before, written so that PostgreSQL can read the index of the words ([below](#the-search)).

### The answer is written once

An answer in JSON was made as a tree of values, each text copied into it, and then written. `db::json_text` writes the JSON straight from the value, with the numbers as JavaScript writes them. A program built for tests writes each answer both ways and stops if the two differ, so every test of an address checks it.

### The search

`explain (analyze, buffers)` on the wiki of 2,003 documents showed that a search read the words of every document, whatever was asked: 22.8 ms and 6,393 buffers for a word that 21 documents have, with the index `documents_search` unused. Two things kept the index out, and both are in the statement:

*   It asked `$1 = '' or d.search @@ q.query`, and no plan that is made for any `$1` can read an index for that. The server knows whether there are words, and writes the statement with the condition or without it.
*   The planner counts `@@` as cheap, and does not count that the words of a document are kept apart from its row and fetched for each one. So reading every row looked cheaper than reading the index. The statement has one more condition, `to_tsvector('simple', d.kind) is not null`, which is true of every document and which the planner counts a hundred times dearer, for each row that a plan reads. The plan that reads only the rows of the index then wins: 0.6 ms and 63 buffers for the same 21 rows. PostgreSQL computes the condition last, for the documents that have the words.

The rows and their order are the same. A test asks 24 searches with three sets of closed folders and six limits, and holds each answer against the statement that the Node server had. If a version of PostgreSQL counts otherwise, the plan is the one of before, and the answer the same.

A word that every document has gains nothing. PostgreSQL then ranks every document and draws the passages of twenty, about 35 ms and 65 ms on that wiki.

### What it costs

All of it was measured on 2026-12-25 on **macOS arm64**, an Apple M3 Max with 16 cores, with the release build and Node 26.13.1, against PostgreSQL 17 in a container on the same machine. Nothing here was measured on Linux: the figures of this server on Linux, after this work, are in [what it costs on Linux](#what-it-costs-on-linux). `ab` sent each address requests for two seconds, 32 at a time. "Before" is the Rust server of `develop` at `fa5f71e`. The Node server is the one of that day, on the same database.

Two wikis: the example, 15 documents, and a wiki of 2,003 documents and 14,724 links that a program wrote, with a page of 100 KB, a page with 201 versions, a logo of 77 KB, and a folder that is closed to the reader of the tables. Every page of the larger wiki has the same common words, so its row of the search for a common word is the worst case.

**Each step, measured when it was made.** The two programs, the one before the step and the one after, were started one after the other two or three times, and the table has the best run of each. The load of the machine was 9 to 38 on 16 cores, from the work of other agents, but for the search, measured at a load of 90 to 100. Requests a second, with the median of a request in milliseconds where it was read. The processor time is the one of the server alone for one request, read from the process before and after 20,000 to 40,000 requests (1,000 for the lists).

| The step | What was asked | Before the step | After |
|---|---|---|---|
| A statement travels on a busy connection | `/api/document` of the example | 1,748 (17.8 ms) | 6,343 (4.7 ms) |
| | `/api/me` of the example | 2,880 | 6,408 |
| | `/api/search`, `/api/documents`, `/api/history` of the example | 6,077; 7,719; 5,485 | 10,364; 13,502; 10,434 |
| | `/api/document` of the larger wiki | 573 | 999 |
| | `read_document` over `/mcp`, the larger wiki | 1,629 | 3,630 |
| The catalog is kept | `/api/document` of the larger wiki, as the owner | 1,005 (30.5 ms) | 5,234 (5.7 ms) |
| | The same as a reader, and as a visitor | 983; 1,001 | 4,547; 5,130 |
| | `/api/comments`, `/api/highlights`, `GET /w/<path>` | 1,017; 983; 1,013 | 6,062; 4,463; 5,003 |
| | `/api/document` of the example | 6,474 | 7,611 |
| The first version and a count, not the history | `/api/document` of a page with 201 versions | 3,313 | 4,887 |
| The drawn pages are kept | `/api/document` of a page of 100 KB | 2,510; 1,555 µs of processor | 2,900; 698 µs |
| | `/api/document` and `/api/highlights` of a page of 4 KB | 336 µs; 381 µs | 276 µs; 260 µs |
| The answer is written once | `/api/documents` and `/api/graph` of the larger wiki | 6,220 µs; 11,840 µs | 3,660 µs; 4,740 µs |
| | Memory after the requests of every address | 232 MiB | 104 MiB |
| The graph is kept | `/api/graph` of the larger wiki | 389 (80.1 ms) | 4,532 (6.9 ms) |
| `/api/me` asks together, and once | `/api/me` of the example, as the owner | 6,510 (4.7 ms) | 11,751 (2.5 ms) |
| | The same as a visitor, and `/api/sign-in` | 7,301; 15,273 | 10,817; 18,683 |
| A document is read once, and `about` counts in the catalog | `/api/highlights` and `read_document` | 4,832; 3,793 | 6,328; 4,651 |
| | `about` over `/mcp` | 2,800 µs | 220 µs |
| The tag of the logo is compared first | `GET /logo` with the tag, a logo of 77 KB | 2,301 (13.7 ms); 700 µs | 9,684 (3.1 ms); 147 µs |
| The page of the screens is kept | A page of the screens alone | 89 to 91 µs | 67 to 70 µs |
| A public page asks together | `GET /w/<path>` and `GET /` of the larger wiki | 4,696; 710 | 5,886; 5,417 |
| | `GET /w/<path>` and `GET /feed.xml` of the example | 6,039; 6,883 | 8,494; 8,399 |
| A restore reads its version once | A restore of a page of 100 KB that changes nothing, 16 at a time | 257 | 315 to 353 |
| The search reads the index | A word that 21 of 2,003 documents have | 110 (232 ms) | 291 (85 ms) |
| The list of the documents is kept | `/api/documents` of the larger wiki | 725 (42.0 ms); 1,710 µs | 6,265 (4.9 ms); 550 µs |
| | `GET /sitemap.xml` of the larger wiki | 693 (44.3 ms) | 4,691 (6.5 ms) |
| | `/api/documents` of the example, which pays for it | 13,109 (2.2 ms) | 11,391 (2.5 ms) |
| | `writing_guide` and `list_documents` over `/mcp` | 940 µs; 6,800 µs | 260 µs; 5,540 µs |

**All of it together, three runs of each server.** The three servers were started one after the other, three times, each on the same database: the Rust server as it was before this work, the Rust server now, and the Node server. Each cell has the lowest and the highest requests a second of the three runs, then the median and the 99th percentile of a request in the best run, in milliseconds. The machine was not quiet: the work of other people held it at a load of 20 to 26 during the runs of the example and of 26 to 38 during those of the larger wiki, on 16 cores. Where the lowest of a cell is far from the highest, one of the three runs met that work.

The example, 15 documents:

| What | Rust before | Rust now | Node |
|---|---|---|---|
| `/api/document` of a page, as the owner | 1,438 to 1,623; 19.1; 36 | 4,999 to 6,570; 4.4; 13.0 | 1,078 to 1,364; 22; 68 |
| The same, as a reader with a closed folder | 1,348 to 1,444; 21; 30 | 4,592 to 5,625; 5.3; 11.4 | 903 to 1,258; 25; 35 |
| The same, as a visitor of the public wiki | 1,089 to 1,662; 18.0; 36 | 2,367 to 6,641; 4.5; 9.5 | 1,340 to 1,543; 19.7; 65 |
| `/api/me`, as the owner | 135 to 2,652; 11.7; 19.3 | 7,637 to 11,196; 2.7; 5.1 | 1,628 to 1,794; 17.3; 24 |
| `/api/me`, as a visitor | 983 to 2,804; 11.1; 17.6 | 9,618 to 10,300; 3.0; 4.7 | 2,132 to 2,603; 12.0; 18.2 |
| `/api/sign-in` | 1,350 to 8,114; 3.8; 6.2 | 17,289 to 17,628; 1.7; 3.3 | 5,320 to 6,810; 4.5; 7.6 |
| `/api/search`, a word that most documents have | 504 to 6,157; 5.0; 7.7 | 9,162 to 10,034; 2.8; 6.3 | 2,693 to 4,470; 6.9; 11.6 |
| `/api/search`, a word that few have | 5,789 to 7,506; 4.1; 6.0 | 11,826 to 13,072; 2.3; 4.7 | 2,966 to 5,300; 5.8; 9.2 |
| `/api/documents` | 2,436 to 7,039; 4.3; 8.2 | 2,319 to 13,224; 2.2; 4.2 | 2,692 to 4,911; 6.1; 12.5 |
| `/api/graph` | 4,175 to 5,179; 5.9; 9.6 | 7,230 to 14,069; 2.1; 3.6 | 2,307 to 4,267; 7.2; 14.9 |
| `/api/history` | 4,004 to 5,106; 6.0; 10.7 | 1,243 to 10,227; 2.9; 5.0 | 2,901 to 3,673; 8.3; 18.0 |
| `/api/comments` of a page | 2,485 to 2,732; 11.3; 20 | 1,259 to 6,424; 4.7; 9.2 | 1,616 to 1,957; 16.0; 25 |
| `/api/highlights` of a page | 2,043 to 2,356; 13.1; 20 | 6,147 to 7,092; 4.3; 7.0 | 1,385 to 1,716; 17.6; 28 |
| `GET /w/<path>`, without scripts | 2,053 to 2,396; 12.9; 21 | 7,510 to 8,385; 3.5; 10.8 | 1,410 to 1,719; 18.0; 28 |
| `GET /`, without scripts | 1,652 to 2,065; 15.0; 23 | 6,211 to 7,246; 4.2; 7.8 | 1,119 to 1,546; 20; 27 |
| `GET /sitemap.xml` | 4,006 to 5,184; 5.9; 9.9 | 10,548 to 11,318; 2.6; 5.6 | 2,143 to 4,242; 7.1; 18.9 |
| `GET /feed.xml` | 2,516 to 3,282; 9.4; 13.7 | 7,176 to 8,111; 3.6; 8.0 | 1,796 to 2,614; 11.8; 20 |
| `read_document` over `/mcp` | 1,366 to 1,772; 17.5; 27 | 4,436 to 5,442; 5.5; 11.5 | 858 to 1,216; 25; 47 |
| A page of the screens alone | 25,133 to 27,330; 1.1; 1.5 | 26,731 to 27,871; 1.1; 1.7 | 18,120 to 20,129; 1.4; 2.9 |
| `/health` | 14,288 to 15,802; 1.9; 3.2 | 18,639 to 20,468; 1.4; 2.5 | 11,986 to 14,747; 1.9; 3.7 |
| Memory of the process at rest | 11 to 11 MiB | 11 to 11 MiB | 150 to 154 MiB |
| Memory two seconds after the requests of one run | 22 to 33 MiB | 32 to 34 MiB | 444 to 609 MiB |

The wiki of 2,003 documents:

| What | Rust before | Rust now | Node |
|---|---|---|---|
| `/api/document` of a page, as the owner | 408 to 419; 76; 106 | 3,881 to 4,826; 6.1; 12.6 | 165 to 201; 153; 195 |
| The same, as a reader with a closed folder | 368 to 468; 66; 86 | 3,040 to 4,182; 7.2; 15.8 | 170 to 199; 148; 181 |
| The same, as a visitor of the public wiki | 247 to 574; 52; 114 | 3,713 to 4,453; 6.6; 17.4 | 175 to 202; 141; 233 |
| `/api/document` of a page of 100 KB | 213 to 414; 72; 120 | 1,644 to 2,221; 13.8; 23 | 74 to 82; 354; 436 |
| `/api/document` of a page with 201 versions | 246 to 412; 75; 104 | 3,781 to 4,236; 7.1; 15.0 | 138 to 170; 154; 199 |
| `/api/me`, as the owner | 1,018 to 1,801; 17.3; 29 | 7,235 to 8,360; 3.6; 7.0 | 780 to 1,314; 22; 30 |
| `/api/me`, as a visitor | 1,516 to 2,465; 12.3; 22 | 5,389 to 8,242; 3.7; 6.4 | 1,127 to 2,102; 14.7; 23 |
| `/api/sign-in` | 4,082 to 5,397; 5.6; 14.6 | 9,129 to 12,494; 2.4; 4.8 | 3,708 to 4,380; 6.9; 13.2 |
| `/api/search`, a word that most documents have | 68 to 86; 329; 412 | 76 to 82; 357; 561 | 78 to 83; 346; 425 |
| `/api/search`, a word that few have | 228 to 336; 92; 121 | 830 to 1,133; 27; 44 | 232 to 372; 82; 110 |
| `/api/documents` | 323 to 458; 64; 137 | 5,065 to 5,903; 4.8; 8.0 | 144 to 159; 186; 257 |
| `/api/graph` | 183 to 222; 141; 181 | 4,093 to 4,425; 6.9; 13.1 | 88 to 97; 305; 432 |
| `/api/history` | 2,476 to 3,998; 7.2; 17.7 | 6,626 to 7,104; 4.1; 10.3 | 2,027 to 2,957; 9.4; 18.4 |
| `/api/comments` of a page | 430 to 627; 49; 68 | 2,480 to 5,308; 5.6; 11.5 | 206 to 244; 129; 173 |
| `/api/highlights` of a page | 456 to 552; 57; 74 | 3,718 to 5,363; 5.6; 12.2 | 184 to 204; 140; 186 |
| `GET /w/<path>`, without scripts | 452 to 564; 55; 89 | 4,146 to 4,764; 6.1; 16.5 | 197 to 213; 142; 184 |
| `GET /`, without scripts | 240 to 273; 108; 177 | 3,575 to 5,061; 5.9; 13.9 | 89 to 116; 243; 262 |
| `GET /sitemap.xml` | 378 to 522; 58; 115 | 2,984 to 4,314; 7.0; 14.7 | 160 to 176; 174; 238 |
| `GET /feed.xml` | 1,279 to 1,520; 18.6; 59 | 1,633 to 2,924; 10.1; 21 | 870 to 1,050; 27; 63 |
| `read_document` over `/mcp` | 1,229 to 1,406; 22; 40 | 2,272 to 3,668; 8.3; 14.9 | 704 to 1,088; 28; 47 |
| `GET /logo` | 1,096 to 1,442; 22; 47 | 1,453 to 1,982; 15.4; 31 | 924 to 1,536; 20; 35 |
| `GET /logo` with the tag of the image | 1,027 to 1,333; 24; 33 | 7,436 to 8,794; 3.4; 6.5 | 1,087 to 1,604; 19.7; 27 |
| A page of the screens alone | 27,075 to 28,008; 1.0; 1.8 | 25,846 to 28,374; 1.1; 1.6 | 16,892 to 18,908; 1.5; 3.4 |
| `/health` | 6,862 to 15,936; 1.9; 3.4 | 19,701 to 20,058; 1.5; 2.9 | 7,545 to 15,309; 1.9; 3.8 |
| Memory of the process at rest | 12 to 12 MiB | 12 to 12 MiB | 154 to 156 MiB |
| Memory two seconds after the requests of one run | 148 to 244 MiB | 90 to 99 MiB | 457 to 564 MiB |

What the figures say, and what keeps them from saying more:

*   **The gain is in the waiting, not in the processor.** On macOS a statement costs about half a millisecond of travel to the container. Before, `/api/document` waited for a free connection for each of its ten statements while 32 requests asked at once. Now it waits three times. On Linux, with the database in a container beside the server, the travel costs less and this part gains less: `/api/document` of the example went from 3,731 to 5,444 a second to 6,145 to 9,460 there, where it went from 1,438 to 1,623 to 4,999 to 6,570 here ([the example on Linux](#the-example)).
*   **The larger the wiki, the more it gains,** where a request read every document: `/api/document`, `/api/comments`, `/api/highlights`, a public page, `/api/graph`, `/api/documents`, the sitemap, the first page. Those cost the same now on 15 documents and on 2,003, while no document changes.
*   **After a change to any document, the next request reads the catalog again,** the next `/api/graph` the graph, and the next list the documents of the list: two statements, two and one, once each, whatever the number of readers. A wiki that is written many times a second reads them that often. What that costs under a burst of writes was not measured.
*   **A search for a common word gains little.** PostgreSQL is most of its time, and the server asks the same of it as before.
*   **The example pays a little for the list:** two small statements that travel together cost more than the one that read 15 rows, about a tenth of a request that takes 2 ms.
*   **Memory.** At rest the server holds 9 to 12 MiB, before and after this work: nothing is kept until something is read. After the requests of every address of the larger wiki it holds 90 to 99 MiB where it held 148 to 244 MiB, and after those of the example 32 to 34 MiB where it held 22 to 33 MiB, because it now keeps what it drew. What it holds for the larger wiki is the interpreter with its three libraries, at most 32 MiB of drawings and 32 MiB of sights, one catalog, one graph and one list, which are about 1.5 MiB together for that wiki by the count of their texts, and what the allocator holds of the answers of 400 and 800 KB that 32 requests asked at once. What each part takes was not measured apart. The step that stopped making an answer as a tree was measured alone at 232 MiB before and 104 MiB after.
*   **`ab` is one thread on the same machine.** For `/health` and for a page of the screens the figure is what `ab` can send.
*   **The load of the machine** is the largest doubt. The runs of one server differ among themselves by more than some steps gain, so a step whose gain is small (the page of the screens, the restore, the feed) is shown by the processor time of the server, or by its own runs side by side, and not by the last tables.
*   **Not measured:** the server of before this work on Linux, but for the example; on a musl build; with more than one server on the database under load; with a wiki of more than 2,003 documents; with a storage of files. This server, after this work, was measured on Linux with PostgreSQL 18 ([what it costs on Linux](#what-it-costs-on-linux)). The observation that the lists answered half as often on a musl build was not looked into on such a build. What the lists cost in this server was the tree of the answer, built from many small pieces of memory, which this work took out, so the difference should be smaller now. That is reasoned, not run.

### What was tried or weighed, and left out

*   **Tried: asking what is closed to a reader in the same statement as the document.** It saved one wait, but the answer to a path in a closed folder then took a time that depended on whether a document is there, which tells a reader something about a folder that is closed to them. The two stay apart.
*   **Tried: writing the rows of the list straight into the answer,** without keeping them. It halved the processor time of `/api/documents` and left the statement, which was most of the time. The kept list took its place.
*   **Weighed: a crate for the stores.** None was added. The stores need three things: a bound in bytes, a value that is left out when it is too large, and the dropping of every entry whose key no longer holds. `db::Kept` does them in about a hundred lines with its documentation, behind one lock that is held for a lookup, and adds no crate whose license and updates are to be followed. A crate such as `moka` would earn its place when a store is contended by many threads, which no measurement here shows. It was not measured against one.
*   **Weighed: keeping the answer of a search.** It depends on the state of the documents and on what is closed to the reader, so it could be kept. A search is seldom asked twice with the same words, and the measurement, which asks one search over and over, would show a gain that people would not have. Not built.
*   **Weighed: keeping the content of a document.** It is the thing that the rules of who reads what protect. It is read through `view` each time.
*   **Weighed: one examination for an approval.** `view` examines the change to know that who decides sees all of it, and `wiki` examines it again under the lock. A lighter question in `view` would be a second copy of the rule of what is seen. The clean way is for `Wiki::approve` to take the examination of `view`, which is a change to the writing path.

### Slow reads

*   **A search for a word that most documents have** ranks all of them and draws twenty passages in PostgreSQL. A wiki of 2,003 documents where every page has the word answers about 75 of them a second. The passages could be drawn by the server from the content it already has for the pages it shows, which would have to be shown to give the same marks as `ts_headline`.
*   **`list_documents` makes a value of JSON of each document** to choose five of its keys, 5.5 ms of processor for 2,003 documents. It could write them straight from the list.
*   **The feed and `recent_changes` ask twice on a wiki with fewer than fifty changes to tell.** The first statement reads 200 changes to keep 50, and when it found fewer the server asks for the next 200, which are none. The loop is in `wiki/changes.rs`.
*   **An approval examines its proposal twice** ([above](#what-was-tried-or-weighed-and-left-out)).
*   **A page with a block of code in a language that highlight.js does not know is drawn at each request,** because the interpreter does not say whether a block without colors is that, or a limit that was hit. `engine` could say which.
*   **`reply::json` still makes a tree.** The modules of this work answer with `db::json_answer`. The others, such as the people and the access, the stories, the sources and the webhooks, answer through `reply::json` as before. Their answers are small. `reply::json` could call `db::json_text` in one line.
*   **The threads.** The server starts one thread for each core, which is what `#[tokio::main]` does. Asked to start four, with `TOKIO_WORKER_THREADS=4`, it held the same 9 to 11 MiB at rest and 94 MiB where it held 113 MiB after the requests of the larger wiki, and answered as many requests, on a machine too busy to say more. The number is set in `main.rs`.

## On Linux

The server ran on Linux for the first time on 2026-12-25, in containers of Docker 29.10.2 on an Apple M3 Max: on `linux/arm64`, which is the processor of that machine, and on `linux/amd64`, which Docker imitates there with Rosetta. **No real x86-64 machine ran it**, and the wiki is not installed anywhere. This section says what is built for Linux, what was run, and what was measured. Where a table has a column for the Node server, it is the server that this one replaced, measured on the same day.

### The image

`Dockerfile` builds the image, and `.dockerignore` names what the build does not read.

```bash
docker build --build-context chart-pp=../chart-pp -t wiki-pp .
```

The context `chart-pp` is a checkout of chart++ whose command line takes `build --html --play-only`, which is how the server builds a story. Its branch `develop` has the flag since its commit `f300b405` of 2026-12-12, and `deploy/compose.yml` takes that branch from GitHub. With an older checkout the image builds and no story plays: the command line refuses the flag.

**Built and started on 2026-12-25, after the Node server was removed.** The image was built in a builder limited to 4 processors and 4 GiB, with the `develop` of chart++ of that day as the context. The stages `stories` and `program` compiled side by side, the second in 2 minutes 53 seconds with its crates fetched, and the builder reached 2.2 GiB. Started with `--example` on an empty database of its own, with 512 MiB, a file system that is not written and no capability, as `deploy/compose.yml` starts it, the container answered `/health` and became healthy, sent the screens, gave the owner a page with its diagram, built a story with the command line inside it and sent its page, answered `POST /mcp` with its 15 tools and the guide of a page, answered 401 to `/api/document` and to `/mcp` without a token, held 34 MiB, and ended at `docker stop` in 0.3 seconds.

| Stage | Image | What it does |
|---|---|---|
| `stories` | `rust:1.98.0-slim-trixie` | Compiles the command line of chart++ from the build context named `chart-pp` |
| `screens` | `node:24-trixie-slim`, on the processor of the machine that builds | `pnpm build` and `pnpm bundles`: the screens and the three scripts of the interpreter. It installs only what `apps/web` and `packages/engine` need, and reads `deny.toml` for the licenses that a package inside a script may have |
| `program` | `rust:1.100.0-slim-trixie` | `cargo build --release --locked` of the program `wiki-pp`. The image of Rust has the C compiler that `aws-lc-sys` and QuickJS-NG are built with. The stage stops when `rust-toolchain.toml` names another version than its own |
| the last | `debian:trixie-slim` | The program, the screens, the notices of the 41 packages inside the scripts, `git`, and the command line of chart++ |

**What the last image holds.** Debian 13.8 in its slim form, which is 78 packages, and 40 more that `git`, `openssh-client` and `ca-certificates` bring: 118 in all. Then five things of the wiki: `/usr/local/bin/wiki-pp` (14.2 MB), `/app/apps/web/dist` (16.1 MB), `/usr/local/bin/chart-pp` (31.7 MB), and `NOTICES.txt` and `LICENSE` in `/usr/share/doc/wiki-pp`. There is no Node, no Python, no `curl` and no `wget` in it. There is a Perl, because the `git` of Debian asks for one: it is 51 MB of the 120 MB that `git` adds.

**`LONELY_CHART_BIN` is set,** to `/usr/local/bin/chart-pp`, and stories are checked and built: the example built its two in the container.

**The base and its license.** Debian is free software under many licenses. The programs of the base that the wiki runs or links are `git` (GPL 2), which the server runs as a program of its own for the mirror, and the C library (LGPL 2.1 or later), which the program links as every program of Linux does. The base also holds programs under the GPL that the wiki never runs, such as `bash` and the core utilities. None of it is linked into the program or changed, and the image of the Node server held the same Debian and the same `git`. The program itself links `libc`, `libm` and `libgcc_s` and nothing else.

**`ca-certificates` is not needed by the server.** Except for an explicit PostgreSQL CA file, the server trusts the roots of Mozilla that are compiled into it (`webpki-roots`), and reads no file of the system: with `/etc/ssl/certs` hidden under an empty folder, it asked Crossref over HTTPS and got its answer ([what only Linux shows](#what-only-linux-shows)). The package is in the image for `git`, which uses it when the mirror pushes over HTTPS, as `openssh-client` is there for a push over SSH. An installation that never pushes the mirror needs neither.

**It runs as the user `wiki`, number 1000,** which was the number of the user `node` in the image of the Node server, so a volume that the Node server wrote is read by this one. `/data` belongs to that user. The image exposes the port 4780 and nothing else.

**The health check needs no other program.** `HEALTHCHECK` runs `wiki-pp --health`, which asks `/health` of the server in the same container ([the flags](#the-flags)). `/health` asks the database, so the container is healthy when the wiki and its database both answer.

**Sizes,** of this image and of the image of the Node server, built on the same day for `linux/arm64`:

| Image | On the disk of the server | As it travels, compressed |
|---|---|---|
| This image | 385 MB | 93.3 MB |
| The image of the Node server | 741 MB | 167.0 MB |

The second column is `docker save` of the image, which keeps its layers compressed: what `docker save wiki-pp \| gzip` of [the install page](online.md#build-somewhere-else) sends. The image for `linux/amd64` travels as 93.3 MB. Of the 385 MB, 110 are Debian, 120 are `git` with what it needs, 32 are chart++, and 30 are the wiki.

**Building it.** With the layers of an earlier build kept, the stage `program` took 1 minute 31 seconds for `linux/arm64`, and the whole image for `linux/amd64`, imitated, 4 minutes 31 seconds with the stage of Node already built. **On a server with 2 processors and 2 GiB the build is at the edge.** Run in a container with those limits and no swap, `pnpm bundles` and then `cargo build --release` passed, the second in 2 minutes, and the container reached the limit of 2 GiB 3,477 times without a process being ended: the system gave back the memory it kept for files each time. A server that also runs PostgreSQL, Caddy and draw.io has less than that. Build on another machine and send the image, as [the install page](online.md#build-somewhere-else) says.

### The checks on Linux

`tools/linux/check.sh` runs `pnpm check`, or the command it is given, on Linux:

```bash
tools/linux/check.sh                                   # pnpm install --frozen-lockfile && pnpm check
tools/linux/check.sh pnpm check:rust                   # one command
LINUX_PLATFORM=linux/amd64 tools/linux/check.sh ...    # on a processor that Docker imitates
LONELY_CHART_BIN=/path/to/a/linux/chart-pp tools/linux/check.sh
tools/linux/check.sh --stop                            # removes its containers, network, volumes and image
```

It copies the checkout as git sees it into a container, so `node_modules`, `target` and `data` are not there, as on the runner of the workflow, whose steps these are. Beside it runs a PostgreSQL 17 with its data in memory, on a network of its own and with no port of the machine. The container sees 2 processors and 3.5 GiB unless `LINUX_CPUS` and `LINUX_MEMORY` say otherwise, its PostgreSQL 1 GiB unless `LINUX_DATABASE_MEMORY` does, and the person in it has no rights.

**What the image of the checks adds to `rust:1.100.0-slim-trixie`,** and the image of the wiki does not have: `git` and `unzip`, which tests run; `rustfmt` and `clippy`; Node 24 with pnpm, copied from `node:24-trixie-slim`; and `cargo-deny` 0.19.9. The C compiler was already there. Nothing else was missing: no `cmake`, no `clang`, no `pkg-config`. `aws-lc-sys` builds with the C compiler alone, and `rquickjs` brings the bindings of QuickJS-NG for both processors, so nothing generates them.

**On `linux/arm64`, `pnpm check` passes whole,** as one command. On 2026-12-25, after the Node server was removed, it passed with 2 processors and 3 GiB: 1,226 tests of the TypeScript in 14 files and 864 tests of Rust, in 11 minutes 5 seconds with every package and crate fetched and compiled in the run, and in 6 minutes 13 seconds with them fetched before and nothing compiled. The tests that need the command line of chart++ ran with one built for Linux, and so did the one that needs `unzip`. **No test failed for Linux: the suite found no defect of the server there and no test that assumes macOS.** The same command passed there on the same day before the Node server was removed, with 2 processors and 4.3 GiB, in 7 minutes 32 seconds with the crates already compiled: 3,772 tests of the TypeScript in 38 files, of which the tests of the Node server were most, and 793 tests of Rust.

What failed on the way was the run and not the wiki, and each is corrected in the script:

*   **Memory.** With 16 processors and no limit, linking the forty test programs took all the memory that Docker had, 7.7 GiB, and the system of Docker ended two processes of another project on the same machine. The script now always limits the container, and builds the test programs without the tables of a debugger.
*   **Two processors and 3.5 GiB** are what the container gets, and 1 GiB its PostgreSQL. Until the Node server was removed the figure was 5 GiB, for its tests: each kept a database inside its own process, about 2 GiB for each processor. Without them the whole check passed with 3 GiB, nothing compiled before: the container reached 2.6 GiB by its own count, which includes the files it holds in memory, and never its limit, and the PostgreSQL reached 320 MiB, its data included, since it keeps them in memory.

**On `linux/amd64`, which Docker imitates with Rosetta,** the image was built and started: it filled the example and built its two stories, read 100 pages, checked three Mermaid diagrams, hashed a password, asked Crossref, and ended at `docker stop` in 0.18 seconds. The whole of `pnpm check:rust` ran there with 4 processors and 3.5 GiB, in under 3 minutes once the crates were compiled: `cargo fmt`, `cargo clippy` and `cargo deny` passed, and of the 794 tests 792 passed, one was left out as on arm64, and one failed. The TypeScript checks were not run there. Two tests failed in those runs:

*   **`tests/mcp.rs`, `a_call_is_kept_when_the_client_leaves_before_the_answer`: a test that assumed a fast machine.** It gave the server 50 milliseconds before the client left, and the imitated processor had not read the request by then, so no call began. The client now leaves when the change of the call is in the database, while its request is still without an answer. Corrected in the test.
*   **`tests/mirror.rs`, `says_why_when_git_is_absent_and_copies_at_the_next_call`: the imitation, and not Linux.** Under Rosetta a program that is not there is started all the same and ends with the code 127, where Linux refuses to start it. A program of ten lines shows it: on arm64 `Command::output` answers `NotFound`, and on the imitated x86-64 it answers a program that ran and ended with 127. So there the mirror says `Command failed: …` where on Linux it says `spawn … ENOENT`. Nothing is changed for it. Whether a real x86-64 answers as arm64 does was not run: no such machine was at hand.

Once, `cargo` stopped under the imitation with nothing running for twenty minutes, and was ended. Four later runs did not stop.

**One defect of the server showed outside the suite,** in the image: a server that waits for its database did not end at `docker stop`. It is corrected in `main.rs`, with a test ([how it ends](#what-the-server-says-and-how-it-ends)).

**The workflow of GitHub has never run.** `.github/workflows/check.yml` was read against what `pnpm check` needs and corrected: the PostgreSQL of the tests takes 300 connections, as `tools/test-db.sh` sets it, since each test has a database of its own; Rust comes from `rust-toolchain.toml` with `rustup toolchain install`, and no version is written a second time; `actions/checkout`, `pnpm/action-setup` and `actions/setup-node` are the releases that run on Node 24; a run ends after 45 minutes; a newer push ends the run of an older one. `actionlint` 1.7.12 finds nothing in it, with its two rules for shell and Python off, since their programs were not there. The options of the PostgreSQL were tried on the same image, and `rustup toolchain install` in the image of the checks.

### What it costs on Linux

Measured on 2026-12-25 on `linux/arm64`, in containers of Docker 29.10.2 on an Apple M3 Max, where Docker has 16 processors, 7.7 GiB and Linux 7.0.14. The server is the image of `Dockerfile`, built from `develop` at `95a1008`, which has the work of [what a reading costs](#what-a-reading-costs) and of [what a publication writes](#what-a-publication-writes). Three containers on one network of Docker:

*   **The server,** limited to 2 processors and 2 GiB with no swap (`--cpus 2 --memory 2g --memory-swap 2g`), with the disk closed to writing and no capability, as in the installation. With that limit its process has four threads.
*   **PostgreSQL 18.6,** limited to 2 processors and 1 GiB, with the settings of its image and its data on a volume.
*   **The programs that ask:** `ab` 2.3, of Apache 2.4.72, and Node 24.24.0, limited to 1 GiB and to no number of processors. A request goes from Linux to Linux and does not pass through macOS.

How each figure is taken:

*   **The start** is the time from the moment `docker run` returns to the first answer of `/health`, asked every 10 ms from the Mac through a port of `127.0.0.1`. It is the only figure that passes through macOS.
*   **The memory** is the resident memory of the process of the server, `VmRSS` in `/proc`, and "the most" is `VmHWM`, the highest it reached. At rest it is 8.4 MiB, of which 1.1 MiB is the server's own and 7.3 MiB are pages of the file of the program, which the system takes back when it needs memory: a server that did nothing was once read at 7.3 MiB.
*   **The requests** are sent by `ab`, 32 at once, each on a connection of its own, for 3 seconds an address, after 1 second of each to open the pool and fill what is kept. Each run starts a new server on a new copy of the database. Three runs of each wiki, one wiki after the other in turn. A cell has the lowest and the highest requests a second of the three runs, and then the median and the 99th percentile of a request in the best run, in milliseconds.
*   **The publications** are sent by the program of [what a publication costs](#publication-costs), from the container of `ab`, one request after the other but for the eight writers. Three runs, each on a new copy: the lowest and the highest median.
*   **The machine was not idle.** Other work held it at a load of 6 to 21 on 16 cores during the runs that are told here. Two runs began or ran at a load of 25 and 26: one of them answered `/api/documents` of the example 3,592 times a second where the others answered 14,444 to 22,979. Both were thrown away and made again.

Two columns are of the same day and of servers that are gone. **The Node server** was measured that morning, before it was removed, under the same limits: once, with `ab` sending each address a fixed number of requests, 1,000 to 5,000, twice. It cannot be measured again. **"This server that morning"** is this server as it was before the work on the readings and the publications, measured three times in that same way. Their rows of memory were read in another order: 100 pages, a diagram, the requests of `ab`, the long page.

#### The example

15 documents and 49 links, filled by `--example`, and open to visitors.

| What | This server | This server that morning | Node server |
|---|---|---|---|
| From the start of the container to the first answer of `/health`, on a database that is ready | 30 to 33 ms, and 29 to 48 ms in the fifteen starts of both wikis | 27 to 30 ms | 613 ms |
| The same, on an empty database: the migrations and the example, in four starts | 308 to 335 ms | 282 to 302 ms | not measured |
| Memory at rest | 8.4 MiB | 8.2 MiB | 147 MiB |
| Memory of the server that just filled the example | 42.0 to 42.1 MiB | 42.1 MiB | not measured |
| After the requests of `ab` below: before any diagram in this server, after the diagram in the other two | 14.7 to 15.2 MiB | 51.2 MiB | 233 MiB |
| After 100 pages were then read at `/api/document`, one at a time | 22.3 to 22.7 MiB | 19.1 MiB | 160 MiB |
| After the first check of a Mermaid diagram at `/api/check`, which took | 52.3 to 53.0 MiB, 195 to 206 ms, and 3 to 4 ms for the next | 49.2 to 49.4 MiB, 196 to 200 ms, and 3 to 5 ms | 187 MiB, 131 ms, and 27 ms |
| After a page of 128 kB was asked 100 times at `/api/preview`, each taking | 56.4 to 56.8 MiB, 2.2 to 2.4 ms | 59.3 to 59.4 MiB, 6.3 to 6.7 ms | 251 MiB, 8.6 ms |
| The same, 60 seconds later | 55.5 to 56.5 MiB | 59.0 to 59.4 MiB | 136 MiB |
| The most that the process held in all of that | 56.4 to 56.9 MiB | not read | not read |
| With 50 sessions of writing together open | 116.5 MiB, on a server that had done nothing else, one run | 156 MiB, after all the rows above | 351 MiB |
| 90 seconds after their connections closed | 105.4 MiB | 156 MiB | 278 MiB |
| With 50 new sessions after that, and 90 seconds after they closed | 123.4 MiB, and the same | 171 MiB, the second not read | 353 MiB |
| The most that the container was charged | 134 MiB in the run of the sessions, and 54 to 60 MiB in the runs of the readings | 177 MiB, and 244 MiB in the run where the 50 new sessions came before the first 50 had ended | 466 MiB |
| The 250,000 edits of the 50 sessions, through 100 connections | 6.9 and 7.0 seconds | 6.8 to 7.1 seconds | 5.3 to 5.5 seconds |
| `/health` | 20,724 to 24,971 a second; 1.2; 2.1 | 24,542 to 26,973 | 6,173 to 11,370 |
| `/api/document?path=concepts/Settlement.md`, as the owner | 6,145 to 9,460; 2.8; 21.4 | 3,731 to 5,444, 6 to 8 ms median | 1,757 to 2,054, 14 to 16 ms |
| The same, as a visitor | 6,060 to 10,967; 2.3; 23.0 | not measured | not measured |
| `/api/me`, as the owner | 9,053 to 18,126; 1.4; 20.9 | not measured | not measured |
| `/api/me`, as a visitor | 11,772 to 21,798; 1.4; 4.2 | not measured | not measured |
| `/api/search?q=settlement`, a word that most documents have | 4,040 to 5,011; 1.7; 77.4 | 3,974 to 4,894, 2 to 3 ms | 3,095 to 3,321, 4 to 5 ms |
| `/api/search?q=mermaid`, a word that few have | 9,075 to 13,880; 1.2; 47.2 | not measured | not measured |
| `/api/documents` | 14,444 to 22,979; 1.2; 10.0 | 9,132 to 14,713, 2 to 3 ms | 5,198 to 5,271, 5 ms |
| `/api/graph` | 22,802 to 24,957; 1.2; 4.5 | 9,763 to 12,983, 2 to 3 ms | 5,634 to 5,681, 5 ms |
| `/api/history?path=concepts/Settlement.md` | 12,148 to 17,652; 1.4; 23.0 | 13,436 to 19,644, 2 ms | 4,520 to 4,564, 5 ms |
| `GET /w/concepts/Settlement.md`, without scripts | 6,896 to 11,432; 2.5; 9.9 | not measured | not measured |
| `GET /`, without scripts | 6,794 to 9,330; 3.0; 10.1 | not measured | not measured |
| A page of the screens alone, `GET /documents` | 13,824 to 25,082; 1.2; 1.8 | not measured | not measured |

The page of 128 kB is drawn once now: the server keeps the drawing, and gives it again to the 99 requests that follow ([what the server keeps in memory](#what-the-server-keeps-in-memory)). The first request took 17.8 to 18.1 ms.

The 50 sessions are those of [writing together](#collaboration-costs): each a page of about 51,000 characters reached by 5,000 edits, with two connections. The program that sends the edits is one process of Node 26.13.1 on the Mac, outside Docker. A session whose connections dropped is kept 60 seconds, so the row after it is read when the sessions are gone. This server ran them once, on a server that had done nothing else: the 50 sessions added 108 MiB to its rest, where they added 97 MiB to the 59 MiB of the server of that morning.

#### A wiki of 2,002 documents

2,002 documents and 19,987 links: the wiki of [what a publication costs](#publication-costs), which a program wrote, with a first page added and open to visitors. Its pages are prose of about 1,500 bytes with ten links each, and no code, formula or diagram. All but five documents have the common word of the search, and 14 have the rare one.

| What | This server |
|---|---|
| From the start of the container to the first answer of `/health` | 29 to 43 ms |
| `/api/document` of a page, as the owner | 3,886 to 4,239 a second; 4.0; 55.3 |
| The same, as a visitor | 4,084 to 4,847; 3.2; 57.0 |
| `/api/me`, as the owner | 14,939 to 18,028; 1.4; 21.3 |
| `/api/me`, as a visitor | 18,135 to 21,680; 1.4; 5.3 |
| `/api/search`, the common word | 144 to 147; 206; 380 |
| `/api/search`, the rare word | 780 to 871; 11.0; 90.2 |
| `/api/documents`, an answer of 383 kB | 4,151 to 4,859; 6.4; 10.9 |
| `/api/graph`, an answer of 983 kB | 1,494 to 1,534; 20.6; 31.8 |
| `/api/history` of a page | 6,091 to 6,642; 1.5; 69.8 |
| `GET /w/<path>`, without scripts | 5,310 to 5,845; 3.0; 50.0 |
| `GET /`, without scripts | 5,362 to 6,033; 2.8; 51.5 |
| A page of the screens alone | 22,586 to 24,341; 1.3; 2.3 |
| `/health` | 23,824 to 25,097; 1.2; 1.7 |

#### The publications

The requests of [what a publication costs](#publication-costs), on the two wikis: the median of a request in milliseconds, the lowest and the highest of three runs, at a load of 9 to 10. The last column is the figure of that section for the larger wiki, on macOS with PostgreSQL in a container that is reached through a virtual machine.

| What | The example | The wiki of 2,002 documents | The same wiki on macOS |
|---|---|---|---|
| A change of one edit | 2.4 to 5.0 | 4.2 to 6.2 | 10.1 to 11.8 |
| A change of 50 edits | 12.2 to 13.7 | 13.6 to 16.1 | 20.7 to 22.0 |
| A move of a page, which 380 pages link to in the larger wiki | 2.6 to 5.7 | 3.8 to 5.5 | 10.3 to 12.2 |
| A proposal | 1.8 to 4.4 | 1.8 to 2.9 | 5.6 to 6.3 |
| An approval | 3.2 to 6.5 | 4.7 to 7.6 | 14.1 to 15.3 |
| A restore | 3.1 to 5.2 | 3.8 to 6.4 | 10.9 to 13.5 |
| 500 new documents in five changes of 100, all five | 179 to 217 | 188 to 221 | 246 to 343 |
| Eight writers at once, 160 changes: changes a second | 454 to 826 | 196 to 221 | 115 to 123 |
| The same: the median of a change, and what nine in ten took less than | 7.8 to 14.3, and 9.8 to 19.0 | 21.6 to 26.6, and 69.8 to 82.7 | not told there |
| Memory of the process after the run, and the most it held | 50.8 to 51.0 MiB, and the same | 13.8 to 13.9 MiB, and 16.1 to 16.4 MiB | 23 to 28 MiB, the most not read |

No change was refused. The example ends at 51 MiB because its pages have Mermaid diagrams, which a publication checks, and the first check loads Mermaid.

**One change of 20 MiB,** sent once to a server on the example: four pages of 5 MiB were published in 1.14 seconds, and the process held 76 MiB at its most, from 11 MiB before. Four files of 5 MiB after them took 0.17 seconds, and the most was 106 MiB. Thirty seconds later the process held 61 MiB.

#### The memory

What the process of the server held, in MiB, and in parentheses the most it had held up to then. Three runs, but for the rows that say one.

| When | The example | The wiki of 2,002 documents |
|---|---|---|
| At rest, 3 seconds after the start | 8.4 | 8.4 |
| 2 seconds after the readings, 32 at once | 14.7 to 15.2 (14.7 to 15.2) | 15.5 to 24.8 (32.9 to 38.3) |
| After the first check of a Mermaid diagram | 52.3 to 53.0 (56.0 to 56.9) | 47.6 to 55.8 (51.7 to 59.8) |
| After the page of 128 kB, 100 times, and 60 seconds later | 56.4 to 56.8, and 55.5 to 56.5 | 51.6 to 55.9, and 51.5 to 55.7 |
| After the publications, on a server that read nothing before | 50.8 to 51.0 (50.8 to 51.0) | 13.8 to 13.9 (16.1 to 16.4) |
| After one change of 20 MiB of pages and one of 20 MiB of files, one run | 61 (106) | not run |
| With 50 sessions of writing together open, and 90 seconds after their connections closed, one run | 116.5, and 105.4 | not run |
| With 50 new sessions, and 90 seconds after they closed | 123.4, and 123.4 | not run |
| The most that the container was charged in the runs of the readings, the files it holds in memory counted | 54 to 60 | 52 to 68 |

**PostgreSQL** was charged 138 to 229 MiB at the end of the runs and 256 MiB at its most, the files it holds in memory counted: 13 to 66 MiB of its own, and 89 MiB that its processes share.

**What the kept things hold** was read in the larger wiki by asking for each of them alone, one request at a time, on a server that had just started. The program does not count what it keeps, so each figure is the growth of the resident memory, with what the allocator took for the answer and did not give back.

| The step | The process then held | More than before |
|---|---|---|
| At rest | 8.4 MiB | |
| `/api/me`: the first connection of the pool and its statements | 9.3 MiB | 0.9 MiB |
| `/api/documents` once: the list, and an answer of 383 kB | 10.9 MiB | 1.6 MiB |
| `/api/graph` once: the graph, and an answer of 983 kB | 15.8 MiB | 4.9 MiB |
| One page as the owner: the catalog, a sight, the interpreter, a drawing | 18.1 MiB | 2.3 MiB |
| The same page as a visitor: a second sight | 18.1 MiB | 0.0 MiB |
| Each of the 2,002 pages once, as the owner: 2.9 MiB of Markdown that became 4.0 MiB of HTML, 1.1 ms a page | 27.9 MiB | 9.8 MiB |
| All of them again, then all of them as a visitor, then the list and the graph again | 28.9 MiB | 1.0 MiB |
| 2 seconds after the readings of the table above, 32 at once, and the most during them | 35.2 MiB, and 47.7 MiB | 6.3 MiB |
| The same readings again, and 60 seconds later | 33.3 MiB, and 33.1 MiB | 1.9 MiB less |

So what the server keeps for a wiki of 2,002 small pages is about 20 MiB above its rest, with every page drawn, and none of its stores is near its bound of 32 MiB. Asked by 32 at once it went 19 MiB above that for a moment, which is the answers on their way: 32 graphs of 983 kB are 30 MiB. On the example the same steps ended at 19.6 MiB, and at 22.8 MiB after the readings of 32 at once.

#### One processor and 512 MiB

The same server limited to 1 processor and 512 MiB (`--cpus 1 --memory 512m --memory-swap 512m`), with PostgreSQL and the programs that ask as above. **It starts, and it answered every address and published every change.** No request failed, no change was refused, and the container never reached its limit: the count of the kernel stayed at 0. Three runs of each wiki, at a load of 6 to 21.

| What | The example | The wiki of 2,002 documents |
|---|---|---|
| From the start of the container to the first answer of `/health` | 30 to 32 ms | 31 to 42 ms |
| Memory at rest | 8.3 MiB | 8.3 MiB |
| 2 seconds after the readings, 32 at once, and the most up to then | 13.6 to 13.8 MiB, and the same | 18.2 to 19.2 MiB, and 33.0 to 38.6 MiB |
| After the first check of a Mermaid diagram, and the most | 51.1 to 51.3 MiB, and 55.2 to 55.4 MiB | 49.4 to 50.1 MiB, and 53.3 to 54.1 MiB |
| After the page of 128 kB, 100 times, and 60 seconds later | 54.9 to 55.1 MiB, and 54.7 to 55.0 MiB | 52.5 to 53.4 MiB, and 52.2 to 53.4 MiB |
| `/api/document` of a page, as the owner | 7,071 to 8,847 a second; 3.3; 11.4 | 4,307 to 4,431; 5.0; 39.6 |
| The same, as a visitor | 6,967 to 8,433; 3.4; 12.0 | 4,452 to 4,827; 4.5; 41.9 |
| `/api/me`, as the owner | 10,791 to 12,770; 2.2; 12.1 | 11,621 to 13,888; 2.1; 12.0 |
| `/api/me`, as a visitor | 10,168 to 13,433; 2.1; 11.5 | 10,190 to 14,117; 2.0; 11.4 |
| `/api/search`, the common word | 4,295 to 4,777; 2.0; 74.1 | 144 to 148; 207; 304 |
| `/api/search`, the rare word | 10,559 to 13,663; 1.6; 31.6 | 868 to 875; 11.0; 90.7 |
| `/api/documents` | 10,986 to 15,931; 1.7; 11.5 | 2,448 to 2,505; 12.8; 19.5 |
| `/api/graph` | 11,213 to 16,900; 1.6; 11.9 | 756 to 810; 38.8; 60.4 |
| `/api/history` of a page | 9,124 to 14,357; 2.0; 11.1 | 5,015 to 6,853; 2.0; 61.1 |
| `GET /w/<path>`, without scripts | 4,636 to 7,696; 3.5; 20.6 | 2,687 to 5,755; 4.2; 30.2 |
| `GET /`, without scripts | 4,430 to 5,662; 4.9; 19.1 | 1,993 to 5,893; 3.7; 38.7 |
| A page of the screens alone | 13,155 to 18,672; 1.2; 26.9 | 14,199 to 18,513; 1.2; 28.1 |
| `/health` | 14,734 to 23,056; 1.2; 11.4 | 22,636 to 22,707; 1.2; 12.6 |
| A change of one edit, median | not run | 4.4 to 5.5 ms |
| A change of 50 edits, median | not run | 14.2 to 16.0 ms |
| Eight writers at once, 160 changes | not run | 191 to 223 changes a second |
| Memory after the publications, and the most | not run | 12.8 MiB, and 15.2 to 15.7 MiB |

With one processor the answers that are large take twice the time: the list and the graph of the larger wiki are answered half as often as with two. What asks PostgreSQL much does not change, because PostgreSQL kept its two processors here.

**The change of 20 MiB,** once: the four pages took 1.14 seconds and the process held 76 MiB at its most, and the four files took 0.18 seconds with 87 MiB at the most. Thirty seconds later the process held 26 MiB, where the server with two processors held 61 MiB and the one of [the whole of a server of 512 MiB](#the-whole-of-a-server-of-512-mib) held 84 MiB. **What is kept,** read step by step as above, ended at 27.2 MiB, then 32.5 MiB after the readings of 32 at once, with 44.4 MiB at the most.

#### The server and PostgreSQL on the same processors

The limits above give two processors to the server and two more to PostgreSQL. A rented server with two processors gives the same two to everything it runs. So the readings and the publications were run again with both containers held to the same two processors of the machine (`--cpuset-cpus 2,3`, with no limit of time on them), and then to the same one (`--cpuset-cpus 2`, the server with 512 MiB). The programs that ask were kept off those processors, and the containers of other projects were not. Three runs of each, at a load of 7 to 20.

| What | The example, two processors for both | The larger wiki, two for both | The example, one for both | The larger wiki, one for both |
|---|---|---|---|---|
| `/api/document` of a page, as the owner | 6,043 to 6,669 a second; 4.7; 11.5 | 1,857 to 3,340; 9.2; 21.6 | 3,166 to 3,633; 8.5; 18.0 | 1,560 to 1,723; 17.9; 37.1 |
| The same, as a visitor | 6,897 to 7,322; 4.1; 10.3 | 2,503 to 3,439; 9.0; 18.0 | 3,747 to 4,347; 7.2; 13.6 | 1,646 to 1,818; 16.9; 35.2 |
| `/api/me`, as the owner | 10,720 to 12,334; 2.2; 7.8 | 10,123 to 11,735; 2.5; 8.0 | 6,481 to 7,224; 4.2; 9.0 | 6,230 to 7,256; 4.3; 8.1 |
| `/api/me`, as a visitor | 13,874 to 18,880; 1.5; 5.0 | 12,392 to 14,778; 2.1; 4.0 | 8,658 to 9,180; 3.3; 7.1 | 8,623 to 9,412; 3.2; 7.0 |
| `/api/search`, the common word | 3,628 to 4,275; 6.4; 20.8 | 146 to 161; 189; 306 | 2,002 to 2,173; 14.3; 28.0 | 80 to 86; 364; 492 |
| `/api/search`, the rare word | 9,245 to 11,385; 2.7; 6.2 | 768 to 837; 36.1; 77.3 | 5,261 to 5,670; 5.5; 11.0 | 383 to 403; 77.4; 222 |
| `/api/documents` | 15,719 to 17,888; 1.6; 4.7 | 3,525 to 4,181; 7.5; 12.5 | 8,906 to 9,619; 3.2; 6.4 | 2,053 to 2,274; 13.8; 23.0 |
| `/api/graph` | 18,936 to 22,888; 1.3; 3.0 | 1,404 to 1,461; 21.6; 33.9 | 10,671 to 11,612; 2.7; 4.5 | 733 to 833; 37.9; 60.2 |
| `/api/history` of a page | 11,340 to 14,536; 2.0; 7.1 | 4,476 to 5,755; 5.3; 15.2 | 6,764 to 7,423; 4.2; 7.4 | 2,569 to 2,865; 10.7; 22.5 |
| `GET /w/<path>`, without scripts | 6,916 to 9,166; 2.9; 14.8 | 3,425 to 4,430; 6.9; 16.0 | 4,720 to 5,743; 5.4; 8.8 | 1,883 to 2,355; 13.0; 28.6 |
| `GET /`, without scripts | 7,133 to 9,234; 3.0; 12.3 | 3,867 to 4,341; 6.9; 17.2 | 4,356 to 4,804; 6.4; 11.5 | 1,872 to 2,538; 12.2; 24.5 |
| A page of the screens alone | 26,374 to 30,211; 1.0; 1.4 | 26,162 to 29,040; 1.0; 2.6 | 29,409 to 32,512; 0.9; 1.6 | 29,184 to 31,512; 1.0; 2.1 |
| `/health` | 26,715 to 32,033; 1.0; 1.5 | 26,345 to 30,350; 1.0; 2.4 | 24,955 to 28,497; 1.1; 2.4 | 21,290 to 28,834; 1.1; 2.3 |
| A change of one edit, median | not run | 3.8 to 7.3 ms | not run | 2.9 to 3.5 ms |
| A change of 50 edits, median | not run | 13.9 to 16.9 ms | not run | 11.5 to 13.5 ms |
| Eight writers at once, 160 changes: changes a second, and what nine in ten took less than | not run | 153 to 206, and 46.6 to 57.8 ms | not run | 206 to 226, and 37.0 to 45.0 ms |
| Memory 2 seconds after the readings, and the most | 15.2 to 15.3 MiB, and the same | 19.6 to 22.8 MiB, and 37.1 to 41.9 MiB | 13.9 to 14.0 MiB, and the same | 18.5 to 20.5 MiB, and 31.9 to 35.6 MiB |

*   **Two processors for both answer about as much as two for each** where the server is most of the work, and less where PostgreSQL is: a page of the larger wiki 1,857 to 3,340 times a second where it was 3,886 to 4,239.
*   **The slow hundredth is gone:** the 99th percentile of the search of the example is 20.8 ms where it was 77.4, and of a page of the larger wiki 21.6 ms where it was 55.3. Why is told [below](#what-the-figures-say).
*   **One processor for both** answers a page of the example 3,166 to 3,633 times a second and a page of the larger wiki 1,560 to 1,723 times, and publishes as fast as two.

#### The whole of a server of 512 MiB

A rented server of 1 processor and 512 MiB holds the server and its PostgreSQL together. So both were held to the same one processor, the server limited to 160 MiB and PostgreSQL to 320 MiB, with no swap, and the larger wiki was read and written once, at a load of 9 to 14.

*   **It starts and it answers.** The first answer came 29 ms after the start. No request failed, no change was refused, and neither container reached its limit: the count of the kernel stayed at 0 in both.
*   **The readings** are close to those of one processor for both in the table above: a page 1,470 times a second, the list 2,140, the graph 775, the search of the common word 79.
*   **The publications:** a change of one edit 3.5 ms, of 50 edits 13.6 ms, 500 new documents 189 ms, and eight writers 205 changes a second.
*   **The memory:** the process held 22.4 MiB after the readings, 53.5 MiB after a diagram and the long page, and 58.3 MiB at its most. A change of 20 MiB of pages and one of 20 MiB of files, on the example, took it to 88.9 MiB, and 83.9 MiB were still held 30 seconds later. PostgreSQL was charged 137 to 205 MiB at the end of the three runs.
*   **Not run under these limits:** the 50 sessions of writing together, which held 116 to 123 MiB with 2 GiB, and Caddy and draw.io, which the installation also runs.

#### What a small server needs

*   **Memory: 2 GiB is enough, with more than half of it free.** In everything told here the process of the server held 123 MiB at its most, with 50 sessions of writing together open for the second time, and 106 MiB in a change of 20 MiB. PostgreSQL was charged 296 MiB at its most under its limit of 1 GiB, the files it holds in memory counted, and the system takes those back. Caddy held 53 MiB and draw.io 283 MiB at rest in [the installation](#the-installation), which was measured before and not again: the whole of it held 490 MiB at rest then. The four highest figures, taken at different moments, add up to 755 MiB.
*   **A server of 1 processor and 512 MiB runs the wiki and its PostgreSQL,** as the section above shows, with a wiki of 2,002 documents. It does not hold the installation as it is: draw.io alone held 283 MiB at rest. The server alone, with 512 MiB for itself, never went above 87 MiB there.
*   **Processor: one is enough for a team.** With one processor for the server and PostgreSQL together, and 32 asking at once, a page of the larger wiki is answered 1,560 to 1,723 times a second and a change is published in 2.9 to 3.5 ms. What a processor limits first is the search of a word that most documents have: 80 to 86 a second on one processor and 146 to 161 on two, in a wiki of 2,002 documents, which is about 12 ms of a processor for each answer, by division.
*   **Disk:** the image is 385 MB, and travels as 93.3 MB ([the image](#the-image)). The database of the example is 9.3 MB and that of the larger wiki 25 MB, as PostgreSQL counts them.
*   **The build needs more than the wiki does** ([the image](#the-image)).

#### What the figures say

*   **The work on the readings shows on Linux too.** A page of the example is answered 6,145 to 9,460 times a second where it was 3,731 to 5,444 that morning, the list 14,444 to 22,979 where it was 9,132 to 14,713, and the graph 22,802 to 24,957 where it was 9,763 to 12,983. The search and the history did not change: PostgreSQL does their work.
*   **A publication takes half the time it takes on macOS,** where each statement travels to a virtual machine: 4.2 to 6.2 ms for a change of one edit on the larger wiki, where it is 10.1 to 11.8 there.
*   **The slow hundredth was the limit on PostgreSQL, and not the server.** `--cpus 2` gives a container two tenths of a second of processor time in each tenth of a second, and stops it until the next when it has used them. PostgreSQL answers each connection of the pool with a process of its own, on the 16 processors of Docker, and uses its share up early. In the 3 seconds of the search of the example the kernel stopped PostgreSQL in 30 of 32 such periods, while the server used half a processor. In the 3 seconds of `/api/document` it stopped PostgreSQL in 29 of 32. So one answer in a hundred waits for the next period: 21 to 77 ms at the document, the search and the history of the example, where the median is 1 to 3. Held to two processors with no limit of time, as a rented server holds them, the same addresses have a 99th percentile of 6 to 21 ms. This was the "slow hundredth of the search" of that morning, 65 to 74 ms in both servers.
*   **The larger answers are bound by the processors of the server.** The graph of the larger wiki is 983 kB, and two processors send it 1,494 to 1,534 times a second, one processor 756 to 810 times.
*   **The server holds about 55 MiB once a diagram was checked,** and most of that is Mermaid in its interpreter, loaded at the first diagram and kept. Before that it holds 15 to 25 MiB. What it keeps of a wiki of 2,002 documents is about 20 MiB.
*   **The Node server took the edits of a session faster,** 5.3 to 5.5 seconds where this server took 6.9 and 7.0. The program that sends them is one process of Node on the machine, outside Docker. Why the Node server was faster here was not looked into.
*   **What stays after a large change varies.** Thirty seconds after the change of 20 MiB the process held 61, 26 and 84 MiB in three runs of three kinds. It is what the C library keeps ([below](#memory-that-is-held-and-the-c-library)).

What keeps the figures from saying more:

*   **The machine was not idle,** and Docker on macOS is a virtual machine. A rented server has other processors. The requests a second say what costs more than what, and by about how much, not what a rented server will do.
*   **Not measured on x86-64.** The imitation is not a processor to measure.
*   **The Node server has one run,** of that morning, and no figure for what was not asked of it then.
*   **One run each:** the sessions of writing together, the change of 20 MiB, what the kept things hold, and the whole of a server of 512 MiB.
*   **The runs with the same processors for both were made on a second PostgreSQL.** Something outside the measurement removed the containers of the machine in the middle of them. The larger wiki was written again by the same program and has the same counts of documents and links, with 15 documents for the rare word in place of 14.
*   **Not measured:** the installation with Caddy and draw.io under load; a wiki of more than 2,002 documents, or one whose pages have code, formulas or diagrams; the search asked by one person at a time.

#### Memory that is held, and the C library

The page of 128 kB was the open question of [what it costs](#what-it-costs): drawn 100 times in a program of tests, it left 340 MB on macOS and 65 MB on Linux. **In the real server on Linux it leaves about 4 MiB**: 52.3 to 53.0 MiB before and 56.4 to 56.8 after, at `POST /api/preview`. The server keeps the drawing, so the page is drawn once. The server of that morning drew it 100 times, and went from 51.2 to 59.4 MiB. The 340 MB are of the allocator of macOS and do not happen here.

**The server gives little memory back to the system, and it does use it again.** The 4 MiB of the long page were still held 60 seconds later. Of the 108 MiB that 50 sessions added to a server at rest, 97 were still held 90 seconds after the connections closed, when the sessions were gone. 50 new sessions then added 18 MiB and not 108: the memory that was free inside the process was used again. After a change of 20 MiB, which took the process to 87 to 106 MiB, it still held 26, 61 and 84 MiB thirty seconds later, in three runs. So the server holds about its highest need, and that is not a leak. It is how the C library of Debian, glibc, keeps memory that a program frees in small pieces.

The server of that morning was built for musl, the C library of Alpine, and for glibc with `MALLOC_ARENA_MAX=2`, and run once each through the steps of that morning. The trial was not made again with the server of today, so the figures of this table are of that server:

| What | glibc, the image | glibc, `MALLOC_ARENA_MAX=2` | musl |
|---|---|---|---|
| At rest | 8.2 MiB | 8.2 MiB | 5.9 MiB |
| After the first check of a diagram | 49.2 MiB | 47.1 MiB | 42.0 MiB |
| After the long page, 100 times, and 60 seconds later | 59.4 and 59.4 MiB | 53.3 and 53.3 MiB | 43.6 and 43.4 MiB |
| With 50 sessions open | 156 MiB | 144 MiB | 161 MiB |
| 90 seconds after their connections closed | 156 MiB | 144 MiB | 46 MiB |
| With 50 new sessions | 171 MiB | 153 MiB | 161 MiB |
| The long page, each draw | 6.3 to 6.7 ms | 6.8 ms | 8.5 ms |
| `/api/documents` | 9,132 to 14,713 a second | 10,543 to 12,696 | 6,501 to 7,137 |
| `/api/graph` | 9,763 to 12,983 | 8,339 to 9,376 | 5,559 to 6,235 |
| `/api/document` | 3,731 to 5,444 | 3,858 to 4,979 | 3,299 to 4,484 |
| `/api/search`, `/api/history`, `/health` | as in the table above | within the same range | within the same range |

*   **For memory, musl is the better base.** It gives back what the server frees: 46 MiB after the sessions where glibc holds 156, and nothing kept of the long page. It also starts lower.
*   **It costs speed where an answer is many small pieces:** the list of the documents and the graph were answered about half as often, in one run. The other addresses did not change.
*   **`MALLOC_ARENA_MAX=2` saves about a tenth** and gives nothing back. It is not set.
*   **The image stays on Debian and glibc for now.** A server of 2 GiB has sixteen times the 123 MiB that the wiki held at its highest, so the memory that musl gives back buys nothing there today, and the speed it costs is paid on every list. Every test of the suite ran on glibc, and the musl build ran only this measurement: the command line of chart++ was not built for it, and the image of the trial had no stories. The trial is not in the repository. It says what an Alpine image would be: the program is 13.8 MB and links nothing, and with `git`, which needs no Perl there, the image was 78 MB on the disk without chart++, where the Debian one is 353 MB without it.

### What only Linux shows

Run in the image, with the disk of the container closed to writing, no capability kept, and `/data` on a volume.

*   **HTTPS to another server.** With `SOURCES=crossref`, `GET /api/sources?q=two-phase+commit+protocol` made the server ask `https://api.crossref.org/works`, and it answered a list of works. Once from the program for arm64, with `/etc/ssl/certs` hidden under an empty folder, and once from the program for x86-64. So the roots that are compiled in and the cryptography of `aws-lc-rs`, which is C and assembly, work on both. The two requests carried the words of the search and the name `wiki-pp`, and nothing of a person.
*   **`docker stop`.** A server with nothing open ended in 0.18 seconds with the code 0. With half of a request open it ended in 2.16 seconds with 0, which is the wait of 2 seconds of [how it ends](#what-the-server-says-and-how-it-ends). A server that still waited for its database did not end by itself, and that is corrected (the same section).
*   **The mirror.** With `WIKI_MIRROR=/data/mirror`, a published change of two documents, one with a name outside ASCII, became one commit by the `git` 2.47.3 of the image, with its author and its day, and a clean folder. `/api/upkeep` showed no problem of the mirror. The home of the user is `/data`, so `git` keeps what it writes for itself on the volume and not on the closed disk.
*   **The volume.** A new volume at `/data` belongs to the user 1000 from the first start, because the folder of the image does. The server made `stories` and `mirror` in it, each with the rights 755 of that user.
*   **The health check.** Docker showed the container as `healthy`, and `wiki-pp --health` ended with 0 inside it.

### The installation

`deploy/compose.yml` is the installation of [Put the wiki online](online.md): the wiki, its PostgreSQL, the proxy, draw.io and the backup.

```bash
cd deploy
cp .env.example .env              # the two names, your name, a password for the database
docker compose up -d --build
docker compose logs wiki          # the address of the owner
```

What the file holds for the wiki:

*   **The image** is built from `Dockerfile`. Its health check is the one of the image, and **the proxy starts when the wiki is healthy**, which is when the wiki and its database answer.
*   **Every variable of [the table of the README](quick-start.md) reaches the server.** The mirror of `WIKI_MIRROR` is a folder of the volume of the wiki, such as `/data/mirror`. `HOST`, `PORT`, `WIKI_DATA`, `WIKI_WEB` and `LONELY_CHART_BIN` are set by the image.
*   **Every secret comes from `.env`,** which git does not hold, or from the environment of the command: the password of the database, the secret of the identity provider, the keys of the bucket and of the model, the address of the email server. The file has none.
*   **A small first process,** `init: true`, hands the signals to the server and collects the programs that `git` leaves behind. `stop_grace_period` is 10 seconds, five times what the server takes at most.
*   **The wiki runs as a user without rights,** over a disk closed to writing but its volume and `/tmp`, with no capability and no way to gain one. Only the proxy has ports of the machine, and the database is on a network with no way out.

Run through the proxy, the two things that stay open pass as they are:

*   **Writing together,** a WebSocket at `/api/together`. Two connections wrote one text through the proxy and each got what the other wrote. Then nobody wrote for 6 minutes, which is past the 5 minutes after which Caddy closes a connection that waits for a request, and the next line still arrived: a connection that became a WebSocket is not under that wait. A session of hours was not run. As its documentation reads, Caddy closes the connections of a WebSocket when its configuration is loaded again, which this installation does only when the proxy starts.
*   **The stream of `/mcp`.** Its sign of life arrived every 15 seconds for 6 minutes, each at its second: `encode` does not hold a stream of events back, and did not compress it.

**The whole installation was started on 2026-12-25** on the machine of the tests, under another name, on a port of `127.0.0.1` over HTTP, with a password made for it. In order:

1.  `docker compose up -d --build` built the image and started the five services. With the image built, a second `up` took 10 seconds, and the wiki was healthy 2 seconds after its start.
2.  Through the proxy: `/health` answered `ok` with the header of Caddy, and the page of the screens came.
3.  The owner signed in with the address of the log, chose an email and a password, and signed in again with them.
4.  A change of two pages was published, one with a Mermaid diagram, and read back. The mirror in `/data/mirror` had its commit, by the name of the owner.
5.  Two editors wrote together, as above.
6.  An agent with the role proposer listed the tools over `/mcp`, called `search`, which found the page, and `propose_change`, which made a proposal.
7.  `docker compose run --rm backup once` wrote a copy of 61 kB. It was restored into a second database of the same PostgreSQL, a second server was started on it, and there the password of the owner signed in and the two documents, their revisions and the two changes were the ones of the first.
8.  `docker compose exec wiki wiki-pp --new-owner-address` printed a new address beside the running server.
9.  `docker compose stop wiki` took 0.2 seconds. Everything was then removed, volumes included.

**Not run:** HTTPS and the certificates of Caddy, since the trial had no name of its own; draw.io behind its own name; a bucket; an email server; an identity provider. Their parts of the file are the ones that the installation of the Node server had: the wiki is the only service that changed.

One thing the trial showed about the machine and not the wiki: the installation makes two networks, and Docker refused the second one, "all predefined address pools have been fully subnetted", on a machine that already had 32. A server that runs only the wiki has two.

### The example and its database

The server needs a PostgreSQL, and a person with a laptop has to get one from somewhere. `tools/local-db.sh` is how:

```bash
pnpm example                           # builds, starts the database of the example, starts the example
pnpm start                             # the same for your own wiki
tools/local-db.sh example --stop       # stops the database. Its data stay
tools/local-db.sh example --forget     # removes it with its data: the next example starts again
tools/local-db.sh wiki --forget lonely-wiki-db   # the same for your own wiki: the loss of its documents
```

| | The example | Your own wiki |
|---|---|---|
| Container and volume | `lonely-wiki-example-db` | `lonely-wiki-db` |
| Reached at | `127.0.0.1:54331` | `127.0.0.1:54332` |
| Image | `postgres:18` | `postgres:18` |
| `DATABASE_URL` of the shell | Not read | Used when set, and then no container starts |
| Without Docker | `EXAMPLE_DATABASE_URL` names a database for the example alone | `DATABASE_URL` |

The script starts the container when it is not running, waits until it answers, and runs the command with `DATABASE_URL` set for that command alone. `--forget` of your own wiki does nothing until the name of its container is said after it, since nothing brings those documents back; the example needs no name. When Docker is not installed it says one sentence: "The wiki keeps its documents in PostgreSQL, and Docker is not installed to start one. Install Docker, or set EXAMPLE_DATABASE_URL to the address of a PostgreSQL database that holds nothing but the example."

**The example cannot get the database of a real wiki by accident,** in two ways. The script does not read `DATABASE_URL` for the example, so an address that is still in a shell is not used: run with the address of another wiki in the shell, the example started on its own container. And the server refuses `--example` on a database that holds another wiki ([the flags](#the-flags)): run with `EXAMPLE_DATABASE_URL` set to a wiki with one page, it ended with its sentence and changed no row.

**The password** is made by chance at the first start, 24 bytes from `/dev/urandom`. It is given to Docker through the environment and not as an argument, it is never printed, and it is in no file of the repository. Docker keeps it with the container, and the script reads it from there each time. The port is published on `127.0.0.1` only.

**What was chosen, and what was not.**

| Way | Why it was or was not chosen |
|---|---|
| One container for the example and one for the wiki, each with its volume. **Chosen** | The example and a real wiki never share a server, so no command of one can reach the other. `--forget` of the example removes one whole volume and cannot touch a document of the wiki |
| The password in a file under `data/`, as the owner first asked | A checkout keeps its own `data/`, and this repository is worked on in several checkouts at once. The second checkout would find the container of the first and not its password. Kept by Docker with the container, the password is where the database is, and every checkout reads it. It is as private there as in `data/`: whoever may ask Docker may also read any file of the person |
| One container with two databases | Less memory: a PostgreSQL that does nothing held 29 MiB. But then `--forget` of the example is a `drop database` on the server of the real wiki, and one mistake in a name is the loss of it |
| A database for each checkout | Each checkout would have its own example. Nothing asks for it yet, and `LOCAL_DB_NAME` and `LOCAL_DB_PORT` already name another container and port for the day one does |
| The profile `postgres` of `docker-compose.yml` | It asks the person to write a password in `.env` and to set `DATABASE_URL`, which is what the example must not read |
| A PostgreSQL installed on the machine, with Homebrew or a package | Works today through `EXAMPLE_DATABASE_URL` and `DATABASE_URL`. Not the default: it is one more thing to install and to keep running, and the script would have to make roles and databases in a server it does not own |
| A PostgreSQL inside the program | Not tried. As read, the crates that offer it fetch the programs of PostgreSQL from another server at the first start, and the wiki fetches nothing when it starts |

**What a laptop needs** is therefore more than Node: Rust and a C compiler to build the program, and Docker or a PostgreSQL. Until 2026-12-25 `pnpm example` needed only Node, because the Node server kept a database inside its own process.

## Limits and known defects

What is known to be missing, wrong, slow or never run, in one place. It is the list to work from, and each entry leads to where the page says more. Most of the defects were in the Node server too: the port gave its answers as they were, the wrong ones among them, so that the two could be compared, and wrote them down.

**Limits that are meant**

*   **PostgreSQL, and nothing else,** keeps the wiki. A laptop needs Docker or a PostgreSQL ([the example and its database](#the-example-and-its-database)).
*   **The interpreter** stops a block of code, a formula and the check of a diagram at a limit of time and of memory ([the limits of the interpreter](#the-limits-of-the-interpreter)).
*   **The layer for agents:** 4 MiB for a body, 100 messages in a request, 128 levels in a body ([the limits](#the-limits)). A cursor of a session nested more than 128 deep closes its connection. So an agent writes through `/mcp` a document of less than 4 MiB, where a person writes 8 MiB through `POST /api/changes`, and is given the first 200,000 units of one.
*   **A story** has the 8 MiB of a document where it is saved and where it is played: `POST /api/story` reads `MAX_CONTENT` bytes of text, and the compiler of chart++ refuses a file of more than 8 MiB itself (`LCL-P012`), and a single text of more than 1 MiB inside it (`LCL-P013`). The command line has 15 seconds and 4 MiB on each output, and four run at once. A change builds a story before it writes it, so one that is too slow is refused at the save, and what is played afterwards is the page that the save kept. A page that was kept is built again when the folder `stories` was emptied or when the command line was replaced, and a story that was near the 15 seconds may then stop playing, with the sentence "The story took longer than 15 seconds to build.". **What a large story costs,** measured on 2026-12-26 with the command line of `data/bin`, twice each, on a Mac with 16 cores that ran other builds at the same time, so the times say what is possible and not what is usual:

    | The story | Its text | The build | Its page |
    |---|---|---|---|
    | The example of the guide and lines that the compiler does not read | 7.9 MiB | 0.2 and 2.4 s | 0.6 MiB |
    | 17,260 boxes in one view, each revealed by an action | 4.3 MiB | 3.0 and 11.2 s | 19.3 MiB |
    | 25,571 scenes over a model of three boxes | 4.0 MiB | 0.8 and 4.6 s | 31.4 MiB |
    | 50,506 scenes over the same model | 7.8 MiB | 2.8 and 11.3 s | 61.4 MiB |
    | 31,500 boxes in one view | 7.9 MiB | 29.3 s, once: refused at the save | not built |

    The page of a story is read whole into memory to be sent, and nothing removes a page from `stories`. The editor of a story asks for a build each time the typing stops for half a second, with the whole text in the request, and each text that plays leaves a page. So an hour of writing in a story of megabytes can leave gigabytes in that folder, which can be emptied at any time. A reader who is signed in may send 8 MiB to be built where it was 1 MiB, with the same limits of time and of four builds at once.
*   **What is kept in memory** is bounded: 32 MiB each for the catalog, the sights, the drawings, the graph and the list. Past it the thing is read at each request ([what the server keeps in memory](#what-the-server-keeps-in-memory)).
*   **A statement of the server** is cut by PostgreSQL after 30 seconds, or what `STATEMENT_TIMEOUT_SECONDS` says, and its request answers 500. The migrations and `--files-to-storage` have no limit. An export, the first copy of a mirror and a publication that waits for others are under it ([a statement has a limit of time](#a-statement-has-a-limit-of-time)).
*   **The answer of another server** is read up to a size: 32 MiB of Crossref, 64 MiB of a file of the bucket and of a model, 1 MiB of an identity provider. The bucket has 300 seconds for a file.
*   **An export** past what a zip without the 64-bit fields holds, 4 GiB or 65,535 files, is an error 500. It was not run.
*   **A link that finds a closed document by its name alone** is listed by `GET /api/upkeep` as a link to nothing, for whoever does not read the document, and so is a link to one closed page in an open folder. Leaving it out would tell that the document exists ([what it is](#what-it-is)).
*   **The email:** `SMTP_URL` takes the options `requireTLS`, `ignoreTLS`, `name`, `servername`, `authMethod` and `tls.rejectUnauthorized`, and with another one every message fails. The server signs in with `PLAIN` or `LOGIN` only, and sends to addresses in ASCII only.

**Not built**

*   **A private CA for HTTP or email.** The server trusts the certificates of Mozilla that are compiled into it, and no variable adds one: an identity provider, a model, a bucket or an email server with such a certificate is not reached over TLS.
*   **Nothing writes most of the fixtures again** ([the tests](#the-tests)). A change of behavior that is meant is written into the expected answers by hand.
*   **Nothing watches the source** and starts the server again after a change.
*   **Nothing compares two versions of the server** request by request, as `pnpm compare` compared this one with the Node server.
*   **Sessions of the protocol for agents, a stream that resumes, a request from the server to the client.** `rmcp` gives them, and was left out for a reason that is gone ([written in the module](#written-in-the-module-and-not-with-rmcp)).
*   **An import.** There is no `POST /api/import`: many documents go in as changes of at most 100 edits.

**Never run**

*   **A real x86-64 machine.** Only the imitation of Docker, where one test of the mirror fails for the imitation ([the checks on Linux](#the-checks-on-linux)).
*   **The workflow of GitHub,** `.github/workflows/check.yml`.
*   **The installation on a rented server:** HTTPS with the certificates of Caddy, draw.io behind its own name, a bucket, an email server, an identity provider ([the installation](#the-installation)).
*   **PostgreSQL 18 under the tests,** which run on 17. The installation and the example use 18.
*   **A musl build under the tests,** and Windows.
*   **A session of writing together that lasts hours,** and a burst of writes while many read.

**Known defects**

*   **`/mcp` takes the token of any principal:** an editor or an owner as well as an agent, and the token of a person's session, though the refusal asks for the token of an agent.
*   **A call that its own request cancels is never answered,** and the connection stays open until the client leaves, while the tool runs and is kept. A tool named as something that every object of JavaScript has, such as `constructor`, answers `Tool constructor disabled` and not `not found`.
*   **No limit** for the streams that one token opens at `/mcp`, for the size of an answer of a tool, for the tools that one request runs at once, which is up to 100, for the line of those who wait for an interpreter, for the time that loading a library takes, or for the messages that wait for an address of a webhook that does not answer.
*   **`GET /api/sign-in` gives the name and the logo of a wiki that is not public to anyone,** which is what the page of the sign-in shows.
*   **`FILES_URL` that is not an address:** the server starts, says so in its first lines, and fails each time a file is kept or read.
*   **A link whose row a hand changed in the database** is not set right by the next change, unless that change can move it.
*   **A save while an update of `yrs` waits for another** is refused with 409, and a connection that sends an update whose beginning never comes keeps the others of that session from saving until the session ends. A second panic of `yrs` while it unwinds from a first would end the process. It was not seen ([what the module does itself](#what-the-module-does-itself)).
*   **One change of more than 2 MiB, in a text that is written in a session, is never saved.** A connection of a session takes a message of 2 MiB at most (`MOST_BYTES` of `together`), and a paste is one message. The server closes the connection, the browser opens it again and sends the same words, and so on every two seconds without end. The line under the bar says that the connection dropped and takes it back, and a save that falls between the two is answered 409, "You are not writing this document with others now. Open it to edit again, and save from there.". The words stay in the editor, and in the draft of the browser when they fit there. A page or a story holds 8 MiB, so the editor takes less than the wiki does: a text that already has megabytes is opened, changed and published, as a story of 3 MiB was, and a larger piece goes in through `POST /api/changes`. Seen on 2026-12-26 with one paste of 2.4 MiB, in a page and in a story.
*   **The server holds about its highest need of memory,** because glibc keeps what a program frees in small pieces ([memory that is held](#memory-that-is-held-and-the-c-library)).
*   **A file of a story whose path has `..`** is an error 500. No caller gives such a path.

**Slow**

*   [What is still slow](#what-is-still-slow) in a publication, and [what is still slow](#slow-reads) in a reading.
*   **The edits of a session of writing together** took 6.9 and 7.0 seconds where the Node server took 5.3 to 5.5, for 250,000 edits through 100 connections. Why was not looked into ([what it costs on Linux](#what-it-costs-on-linux)).
*   **One answer in a hundred is slow where PostgreSQL has a limit of processor time.** In a container of PostgreSQL limited with `--cpus 2`, one search in a hundred took 70 to 77 ms on Linux where the median took 2 to 3, and it was the same in the Node server. The kernel stops PostgreSQL when it has used its share of a period. On the same two processors without that limit it took 14 to 25 ms ([what the figures say](#what-the-figures-say)).
*   **`recent_changes` with `since`** reads the last 100 changes and then keeps the newer ones. A batch at `/mcp` runs up to 100 tools at once, each with a connection of the pool. A message is checked more than once on its way ([what it costs](#agent-costs)).

## How it replaced the Node server

**From here to the end, this page is history.** It says how this server took the place of the one written in Node, in `apps/server`, between 2026-12-24 and 2026-12-25: what was done, what was measured of both, what stays of the Node server, how to go back, and what changed for whoever ran it. The Node server, its tests, `pnpm compare`, `pnpm server` and the tools under `tools/compare/` that these sections name are no longer in the repository. They are in git, in the commit before the one that deleted them:

```bash
git log --diff-filter=D --format=%H -1 -- apps/server/package.json    # the commit that deleted the Node server
```

### How the port was made

**The TypeScript was the specification.** A port gave the same answer: the same status, the same JSON with the keys in the same order, the same words in an error. What looked wrong in the TypeScript was ported as it was and written down ([limits and known defects](#limits-and-known-defects)), not corrected on the way. The work went module by module, each in its own branch, in groups whose modules needed nothing of each other: first the foundation, then the modules that speak to other servers or take a text and give a text, then `wiki` and `view`, then what stands on them, and last the layer for agents and the addresses that join several modules.

**Three things kept the two servers the same while both existed.** The fixtures, written by the Node code and read by the tests of both ([the tests](#the-tests)). A test that read the list of migrations out of `db.ts` and failed when the Rust list was not the same statements in the same order. And `pnpm compare`, which started both servers, each on a new database, sent them the requests of `tools/compare/requests/`, and printed every answer that differed: the status, the body, the headers that matter and the cookies. On 2026-12-25 it sent 9,954 requests, and the answers differed only where [the list below](#what-changed-from-the-node-server) says. The mirror and writing together had scripts of their own, since neither is one request and one answer: `tools/compare/mirror.mjs` sent 35 changes to both servers, each with a mirror folder of its own, and compared the commits, down to the names that git gives them, and every command of git that each server ran; `tools/compare/together.mjs` ran the sessions of [writing together](#writing-together).

**Each file of the Node server, the Rust that took its place, and its tests.**

| File of the Node server | Rust | Tests |
|---|---|---|
| `config.ts`, `errors.ts`, `db.ts` | `config.rs`, `errors.rs`, `db.rs`, `migrations.rs` | Beside the code, and `tests/migrations.rs` |
| `passwords.ts` | `passwords.rs` | Beside the code: the two tests of `accounts.test.ts`, and fingerprints made by the Node server |
| `second-factor.ts` | `second_factor.rs` | Beside the code: the first two groups of `second-factor.test.ts` |
| `principals.ts` | `principals/` | `tests/accounts.rs`, `tests/groups.rs`, `tests/second_factor.rs` |
| `app.ts`, what stands in front of every address | `app.rs`, `auth.rs`, `input.rs`, `web.rs`, `reply.rs` | `tests/http.rs`, and beside the code |
| `main.ts` | `main.rs` | `tests/main.rs`, which starts the program: what it prints and in which order, that the token of the owner is printed once, how it ends when asked and when it cannot start, each flag, and the test of `store.test.ts` that moves the files to the bucket |
| `merge.ts` | `merge.rs` | `tests/merge.rs`, and beside the code: the merges of `wiki.test.ts`, 1,013 merges and 2,026 comparisons of lines made by the Node code |
| `related.ts` | `related.rs` | `tests/related.rs`: `related.test.ts`, the documents close to a text of `http.test.ts`, and 376 texts |
| `mentions.ts` | `mentions.rs` | `tests/mentions.rs`: the mentions of `highlights.test.ts`, and 604 texts |
| `guides.ts` | `guides.rs`, `guides/texts.rs` | `tests/guides.rs`: the guides of `http.test.ts` as far as `crates/core` checks an example. The texts were written from `guides.ts` by a script until the switch |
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
| `wiki.ts` | `wiki/mod.rs`, `wiki/changes.rs`, `wiki/changes/near.rs` | `tests/wiki.rs`: `wiki.test.ts`, the example and the guides of `http.test.ts`, and a test for each refusal and each statement that the TypeScript tests left out. `tests/writes.rs`: the rows that a publication leaves, alone and beside another ([what a publication writes](#what-a-publication-writes)) |
| `view.ts`, and the addresses that need only `wiki` and a view | `view.rs` | `tests/view.rs`: `view.test.ts`, and each address. `tests/groups.rs`: the rules of folders of `groups.test.ts` with the documents. `tests/accounts.rs`: what a visitor reads |
| `markdown.ts` | `markdown/` | `tests/markdown.rs`, and beside the code of the four files that read an address |
| `mermaid.ts` | `mermaid.rs`, `engine/` | `tests/mermaid.rs`, also through `wiki.check` and a change that is saved, and `tests/engine.rs` |
| `favorites.ts` | `favorites.rs` | `tests/favorites.rs`: the three of "favorites" in `own.test.ts`, and each refusal |
| `reads.ts` | `reads.rs` | `tests/reads.rs`: `reading.test.ts`, what the table keeps and what it does not, and each refusal |
| `settings.ts` | `settings.rs` | `tests/settings.rs`, and beside the code: the fifteen of the name, the logo and the menu in `own.test.ts`, each refusal in its order, the headers of the logo, and outside addresses as Node reads them |
| `mirror.ts` | `mirror.rs` | `tests/mirror.rs`: the three of "the mirror in git" of `files.test.ts`, each command of git, the limits, the failures, and the commits that `mirror.ts` wrote for the same changes |
| `example.ts` | `example.rs` | `tests/example.rs`: the example of `http.test.ts`, the files of `examples/payments`, and the rows that `fill()` of the Node code leaves. `tests/main.rs`: the flag `--example` |
| `mcp.ts`, and `ALL /mcp` of `app.ts` | `mcp.rs`, `mcp/` | `tests/mcp.rs`: the seven of "the layer for agents" in `http.test.ts`, 491 requests and 12 lists of tools that the Node server answered, and a test for each way to reach a tool without the right to it. `tests/agent_kit.rs`: `kit.test.ts`. Beside the code: 382 moments as `Date.parse` reads them |
| The addresses of `app.ts` that join several modules: `GET /api/me`, `GET /api/sign-in`, `GET /api/document`, `GET /api/upkeep` | `shell.rs` | `tests/shell.rs`: each value of the four answers with the lowest role that gets it, the next lower one that does not, and a visitor, the keys in their order, each refusal, the wrong questions, and documents of every kind, moved and deleted. The tests of the Node server that asked these addresses are in the file of their module |

**Each test file of the Node server, and where its tests are.** Each test asks what the TypeScript asked, at the same address.

| Test file of `apps/server/test` | Tests | Where they are |
|---|---|---|
| `accounts.test.ts` | 15 | `tests/accounts.rs`, with the email in `tests/mail.rs`, the webhooks in `tests/webhooks.rs`, the following in `tests/notices.rs`, and the two of the passwords beside `passwords.rs` |
| `groups.test.ts` | 10 | `tests/groups.rs` |
| `own.test.ts` | 19 | `tests/settings.rs` (15), `tests/favorites.rs` (3), `tests/view.rs` (1) |
| `reading.test.ts` | 10 | `tests/reads.rs` |
| `second-factor.test.ts` | 31 | `tests/second_factor.rs`. The two of the address for a forgotten password are also in `tests/mail.rs`, through `POST /api/forgot` |
| `http.test.ts` | 22 | `tests/http.rs` (3), `tests/mcp.rs` (7), `tests/stories.rs` (4), and the others in `tests/markdown.rs`, `tests/engine.rs`, `tests/mermaid.rs`, `tests/related.rs`, `tests/sources.rs`, `tests/wiki.rs`, `tests/example.rs`, `tests/guides.rs` and `tests/highlights.rs` |
| `kit.test.ts` | 9, three of them once for each of the four skills | `tests/agent_kit.rs` |
| `wiki.test.ts` | 16 | `tests/wiki.rs` (15), with eleven tests more, and `tests/merge.rs` (1) |
| `related.test.ts` | 5 | `tests/related.rs` |
| `files.test.ts` | 10 | `tests/files.rs` and `tests/mirror.rs` |
| `highlights.test.ts` | 19 | `tests/highlights.rs` (17), `tests/mentions.rs` (2) |
| `comments.test.ts` | 3 | `tests/comments.rs` |
| `view.test.ts` | 10 | `tests/view.rs` |
| `together.test.ts` | 13 | `tests/together.rs`, over a real WebSocket, with thirty tests more |
| `notices.test.ts` | 11 | `tests/notices.rs` (6), `tests/mail.rs` (5) |
| `webhooks.test.ts`, `sources.test.ts` | 6, 5 | `tests/webhooks.rs`, `tests/sources.rs` |
| `store.test.ts` | 5 | `tests/store.rs` (4), `tests/main.rs` (1), which starts the program with `--files-to-storage` |
| `meaning.test.ts`, `oidc.test.ts` | 3, 4 | `tests/meaning.rs`, `tests/oidc.rs` |
| `public.test.ts` | 20 | `tests/public.rs` (16), `tests/markdown.rs` (4) |
| `fixtures.test.ts`, `fixtures.highlights.test.ts`, `fixtures.public.test.ts`, `pages-fixtures.test.ts` | | Not ported. They wrote the fixtures and held the TypeScript to them. The fixtures stay |

The Rust tests also hold what no test of the Node server asked:

*   `tests/sources.rs`, `tests/store.rs`, `tests/meaning.rs` and `tests/oidc.rs`, against what the Node code answered for the same input (`tests/node/`): each work of Crossref and each refusal, the signature of each request to the bucket and the tries after a busy answer, each passage, vector and answer of the search by meaning, each token that `jose` believes or refuses, and when the keys of a provider are asked again.
*   `tests/highlights.rs`, `tests/comments.rs` and `tests/public.rs`: every case of `highlights.json` and every answer of `public.json`; each rule of privacy of a highlight, with someone who tries to break it; the limits of a passage, of a note and of a page, counted in the units of JavaScript; what each address answers, with its keys in their order, and each refusal with its words; who resolves and who removes a comment; the comments of a closed folder; 35 texts made to break out of a comment, read back tag by tag; that a comment made through its address tells the notices; a title, a path, a name and a text made to break out of a public page, in every place where the server writes them, and in the feed and the sitemap read as XML; a page of the screens that is not as `public` expects; and what a visitor does not read, asked of the module by every form of its path.
*   `tests/notices.rs` and `tests/mail.rs`: what each address answers to a body that is wrong and to who may not ask, every message of `mail.json` and every answer of `notices.json`, a message that leaves over SMTP and arrives as it was written, the sign-in to the server of email, and sixteen ways for a message to fail, none of which may say the password of `SMTP_URL`, the address itself or a token that the message carried.
*   `tests/mirror.rs` and `tests/example.rs`, since `fill` had no test in TypeScript: every command of git with its arguments, its input and its environment, in order; the two dates of a commit; a restore, an image, a file, a path outside ASCII and one that starts with a dash; a push, and a push that fails; six calls at once; git that is absent, that fails, that says more than 64 MiB and that takes too long, with the lock that it must not leave; the mirror of a server after `POST /api/changes`; the commits and the rows of `tests/node/example.json`; and three things that stop the mirror ([limits and known defects](#limits-and-known-defects)).
*   `tests/favorites.rs`, `tests/reads.rs` and `tests/settings.rs`: each refusal with its words (a role, a visitor, an agent, a body of the wrong shape, a name, a label and an address that are too long, a logo that is not an image, a menu that is too long), that a body is read before or after the role as the Node server read it, the keys of an answer in their order, the headers of the logo and each form of `If-None-Match`, a favorite and a logo that follow a document that moves, the columns of `reads` and that no other table changes when a document is opened, the half hour document by document, and what the list of the unopened leaves out.
*   `tests/stories.rs` and `tests/files.rs`: the limits of time and of output of the command line, four builds at once, the folder of a build and its removal, the name of a page, and the archive in the hands of `unzip`.
*   `tests/markdown.rs`, `tests/engine.rs` and `tests/mermaid.rs`, for what the Node server got from Node itself: that the deepest page is read on half the stack of a thread of the server, that a call past a limit is stopped and the next one answered, and that many ask the interpreter at once.

### The walk through the screens

On 2026-12-24 the screens of `apps/web`, built with `pnpm build`, were used in a browser against the Rust server alone, and then the same was done against the Node server. This section says what was done, what the pages showed, what failed, and what the two servers cost for the same requests.

**How it was done.** The release build of the server, on a port of its own, started with `--example`, a database made for it in the PostgreSQL of the tests, and `WIKI_WEB` set to `apps/web/dist`. Headless Chromium 159, driven by `playwright-core` 1.64.1, held five browsers that share nothing: the owner, an editor, a proposer, a visitor, and a visitor with scripts turned off. A script did each step as a person does it, by the words on the buttons, and wrote down what the page showed, every request that was answered with a status from 400 up, every error of the console, and a picture. The script is not in the repository: it has no place in `pnpm check`, which starts no browser.

**What was done, and what the pages showed.** All 38 steps did what they were asked to, on the Rust server.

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
| The editor selected words of a page with the mouse, and added a note | The words marked in the page, and the passage with its note in **Notebook**, which was named Highlights that day |
| The editor marked a page as a favorite | The page at the top of the editor's sidebar |
| **Upkeep** | The open comment, the page that is linked and not written, the page that nothing links to, and the pages opened most |
| The owner attached an image while editing, and published | `![[notes/square.png]]` in the text, and the image in the page |
| **Settings**: a name, the image as the logo, and two links in the menu, one of them to another site | "The settings are saved.", and the name, the logo and the menu in the editor's sidebar and in the title of the tab |
| Each kind of diagram opened in its editor and as a page: Mermaid, Excalidraw, BPMN, draw.io and a story of chart++ | The text and the drawing of Mermaid, the canvas of Excalidraw, the process of BPMN, and the first scene of the story in its frame, with the controls to play it. draw.io says that it is not connected, since no draw.io ran |
| Writing together: the owner and the editor opened the editor of one page and typed at once, and the editor published | Each saw the other's words and cursor, and "Writing this with". Both texts were the same. The page was saved under the editor's name with the words of both, and the owner's window said "Eva published this text. You go on from that version." |
| The owner opened the wiki to anyone. A browser with scripts turned off asked for the new page and for the home page | The page with its title, its formulas, its code in colors and its image, the Mermaid diagram as its text, and links to other pages. `/feed.xml`, `/sitemap.xml` and `/robots.txt` answered |
| A visitor with scripts on | The page and a sidebar without what a visitor may not do. `/api/me` says `visitor: true` |
| The owner signed out | The sign-in, and `/api/me` says nothing of the owner |

**What failed.** Five requests were answered with an error, each of them expected: `GET /api/me` with 401 the three times that someone opened the wiki before signing in, and `GET /api/document` with 404 twice for the page that did not exist yet when the editor opened. The console had those five lines and, in the editor and the page of an Excalidraw drawing, two more that the server has no part in: `Permissions policy violation: unload is not allowed in this document.` and a font that Excalidraw could not reduce because the policy of the page refuses `unsafe-eval`. The drawing shows in both cases. The error 185 of React, seen before in the editor, did not appear.

**Against the Node server,** started with `--example` in its PGlite, the same script showed the same in the 38 steps, with the same five requests and the same lines in the console. One thing differed: the day under the title of the public page, read without scripts shortly before midnight in a time zone three hours behind UTC. The Rust server said the day of UTC and the Node server the day of the machine, which is [a known difference](#what-changed-from-the-node-server).

**An agent.** After the screens, a second address for the owner was made with `--new-owner-address` beside the running server, the owner gave access to three agents, and the client of `@modelcontextprotocol/sdk` 1.32.2 spoke to `/mcp` as each. An agent that proposes was listed 15 tools, read the wiki, proposed a change, was refused when it tried to publish alone, and commented on a passage. It waited 17 seconds with the stream of the server open, and a `ping` after it answered. An agent that publishes alone under `drafts/` published there and was refused outside. A reader was listed 10 tools, and `propose_change` came back as not found. The client reported no error, and the owner then read the two proposals, the published page and the two comments at the addresses of the screens.

**Not walked:** the visual editor, where the text was written in the Markdown tab only. A draw.io diagram in its editor, which needs a draw.io. The sign-in with a password, a second factor or an identity provider, and the email, which the tests hold. A phone.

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
*   **The Rust server answered on all the cores, and the Node server on one.**
*   **The memory of Node** is the whole process as `ps` reports it, with what its collector has not freed.
*   **The wiki is small:** 15 documents.
*   **Figures of the Node server started with `--example`** are not of PostgreSQL: with that flag it keeps the wiki in a PGlite inside its own process and does not read `DATABASE_URL`. Measured that way earlier the same day it answered `/api/document` 471 to 497 times a second, with 608 to 919 MiB of memory.

**The statements.** With the statements of PostgreSQL written to its log, each request of the table below was sent once to each server, on the same rows. On that day both servers made the same statements. The server makes fewer now ([what each address asks](#what-each-address-asks)).

| The request | Statements on 2026-12-24, in both servers |
|---|---|
| `/api/document` of a page, as the owner | 10 |
| The same as a reader or as an agent, who are asked what is closed to them | 11 |
| The same as a visitor of a public wiki | 9 |
| `/api/document` of a diagram, as the owner | 8 |
| `/api/document` of a page in a folder that is closed to who asks | 2 |
| `/api/me`, as the owner and as a visitor | 6 |
| `/api/sign-in` | 2 |
| `/api/upkeep`, as the owner | 8 |

The figures of this section are of the port as it was on that day, when it read as the Node server read. What the server asks and keeps now, and what that was measured to cost, is in [what a reading costs](#what-a-reading-costs). One statement that looks spare is needed: `/api/sign-in` reads what is closed to a visitor, to know whether the logo is in a closed folder.

### The switch

The switch is the change after which this server runs the wiki and `apps/server` is gone. It was made on 2026-12-25, in the branch `feature/rust-server-runs-the-wiki`, in this order:

1.  **The published migrations went into a fixture.** `fixtures/server/migrations.json` holds the 14 lists of statements that `db.ts` of the Node server had. The test that compared the Rust list with `db.ts` passed one last time, and the test of today compares the Rust list with the file ([the tests](#the-tests)). The comments that only `db.ts` had were carried into `migrations.rs`.
2.  **The tests stopped reading the Node server.** `tests/engine.rs` read the versions of the three libraries in the package of the Node server, and reads them in the scripts that the server packs. One test of `tests/files.rs` opened the export with `fflate`, a package of the Node server, and was deleted: `opens_with_unzip` beside it opens the same archive. `tools/fixtures/engine.mjs` was pointed at `packages/engine` and gave again every one of the 6,988 answers that it had given with the packages of the Node server.
3.  **What was built beside the Node files took their names.** `Dockerfile.rust` became `Dockerfile`, `Dockerfile.rust.dockerignore` became `.dockerignore`, and `deploy/compose.rust.yml` became `deploy/compose.yml`. `pnpm start` and `pnpm example` are what `pnpm start:rust` and `pnpm example:rust` were. `pnpm server`, which watched the files of the Node server, `pnpm compare` and `pnpm test:copy` went.
4.  **The Node server was deleted, with what only worked with it:** 118 files. The 65 of `apps/server` were 36 of the server, 28 of its tests and its `package.json`. The 32 of `tools/compare` started both servers. 15 of the 17 of `tools/fixtures` ran the libraries of the Node server, and the two of the interpreter stay. The others are `tools/guides.mjs`, the two files of the copy of a wiki kept in PGlite, and the three scripts of `crates/server/tests/node/`.
5.  **The lockfile was written again.** 117 of its 551 packages left, the ones that only `apps/server` reached, and none entered. Seventeen of them it named itself: `@electric-sql/pglite`, `@hono/node-server`, `@modelcontextprotocol/sdk`, `aws4fetch`, `fflate`, `hono`, `jose`, `markdown-it`, `markdown-it-footnote`, `nodemailer`, `pg`, `uqr`, `ws`, `zod`, `@types/markdown-it`, `@types/pg` and `@types/ws`. The other hundred are what those brought, `express` and its parts among them. Eight that it named stay, because the screens or the scripts of the interpreter ask for them: `@vscode/markdown-it-katex`, `diff`, `highlight.js`, `lib0`, `mermaid`, `y-protocols`, `yjs` and `fast-xml-parser`.
6.  **The guides became a file that people edit.** `crates/server/src/guides/texts.rs` was written from `guides.ts` by a script. It now says, in the guide of a page, how a diagram is written in the text of a page, which the Node server did not draw.
7.  **The pages were written for one server:** this page, the README, the architecture, the install page, the roadmap, and the names of files and commands in the others.
8.  **It was checked.** `pnpm check` passed on macOS, with 1,226 tests of the TypeScript in 14 files and 864 tests of Rust, and on Linux in a container ([the checks on Linux](#the-checks-on-linux)). The image was built from the renamed `Dockerfile` and answered `/health`, a page and `POST /mcp` on a database of its own. The example was started from the checkout and used in a browser: the owner signed in with the printed address, opened a page, put a diagram in its text, published it, and searched.

An installation that ran the image of the Node server takes the change as an update, with the same database, the same volume and the same names ([the install page](online.md#from-an-installation-of-before-2026-12-25)).

### What stays, and what it means

The files that the Node server wrote stay, because the tests read them: 47 files in `fixtures/`, 14.6 MB, and 6 in `crates/server/tests/node/`, 1.1 MB.

| Files | What wrote them | Now |
|---|---|---|
| `fixtures/core/`, 8 files | `packages/core/test/fixtures.test.ts`, with `UPDATE_FIXTURES=1` | Still written by that test. `packages/core` stays, since the screens use it |
| `fixtures/server/migrations.json` | A script, once, from `db.ts` of the Node server | `tests/migrations.rs` adds a new migration to it, with `UPDATE_FIXTURES=1` |
| `fixtures/server/`, the other 11 files | Three test files of the Node server | Nothing writes them again |
| `fixtures/markdown/`, 24 files | `tools/fixtures/markdown.mjs` and `links.mjs`, with the `markdown-it` of the Node server | Nothing writes them again |
| `fixtures/engine/`, 3 files | `tools/fixtures/engine.mjs`, with highlight.js, KaTeX and Mermaid | Still written by that script, from the libraries of `packages/engine` |
| `crates/server/tests/node/*.json`, 6 files | `example.mjs`, `fixtures.mjs` and `mcp.mjs` beside them | Nothing writes them again. One answer of `mcp.json` was changed by hand at the switch, with the guide of a page |
| `crates/server/src/guides/texts.rs` | `tools/guides.mjs`, from `guides.ts` | A file that people edit |
| `crates/server/src/markdown/unicode.rs`, its lists of characters | `tools/fixtures/links.mjs --tables`, from the package `uc.micro` | Nothing writes them again. A test holds them to `fixtures/markdown/links-unicode.json` |

**They stopped being a comparison and became a record.** Until the switch a fixture said what the Node server answers, and a test failed when the Rust server answered something else. Now a fixture says what the Node server answered on its last day ([the tests](#the-tests)).

### How to go back

*   **Revert the commits of the switch,** on a new branch: `git revert --no-commit 4347375^..<the merge of feature/rust-server-runs-the-wiki>^2`, and then `git commit`. `4347375` is the first commit of the switch, and the second parent of the merge is the last. It brings back `apps/server`, the tools, the lockfile and the files that were renamed, and takes back what the same commits wrote for one server: these pages, the fixture of the migrations, and the guide of a page. `git revert -m 1` of the merge does the same when the merge brought nothing but the switch. `pnpm install` then brings the packages back. On a server, `docker compose up -d --build` then builds the image of the Node server again.
*   **The database goes both ways.** The two servers have the same 14 migrations, so a database that one wrote opens with the other: this server opened two that the Node server had written ([a wiki kept in PGlite](#a-wiki-kept-in-pglite)), and the reverse was shown when the modules were ported. This holds until a migration is added, which the Node server would not know. From then on, go back with the copy of the database of before the update, as [the install page](online.md#update) says.
*   **The row `example` of the table `settings`,** which this server writes in the database of the example, is not read by the Node server.
*   **The example and a wiki of `pnpm start` are in PostgreSQL,** in the containers of `tools/local-db.sh`. The Node server of `pnpm example` kept its own in `data/example/db`, and reads that folder again, as it was left. To give the Node server a wiki of this one, start it with the `DATABASE_URL` of the container.
*   **A wiki that was copied from PGlite** is still in its folder, which nothing changed. What was written after the copy is only in PostgreSQL.

### A wiki kept in PGlite

The Node server kept a wiki in PGlite, in `data/db` or `data/example/db`, when no `DATABASE_URL` was set. This server does not read those folders, and nothing deletes them. `tools/pglite-to-postgres.mjs` copied such a wiki to PostgreSQL. It used the PGlite and the `pg` of `apps/server`, so it left with the Node server, and runs from a checkout of the commit before:

```bash
git worktree add ../lonely-wiki-node "$(git log --diff-filter=D --format=%H -1 -- tools/pglite-to-postgres.mjs)^"
cd ../lonely-wiki-node && pnpm install --frozen-lockfile
tools/local-db.sh wiki node tools/pglite-to-postgres.mjs ../wiki-pp/data/db
tools/local-db.sh example node tools/pglite-to-postgres.mjs ../wiki-pp/data/example/db
DATABASE_URL=postgres://wiki:password@127.0.0.1:5432/wiki node tools/pglite-to-postgres.mjs ../wiki-pp/data/db
```

**The recipe was run once after the deletion,** on 2026-12-25, as far as a wiki of its own allows: the commit before the deletion was unpacked into a folder, `pnpm install --frozen-lockfile` brought its packages, and the test of the tool, which makes a wiki in PGlite with the code of the Node server and copies it into a new database of the PostgreSQL of the tests, passed its 4 tests. The lines that copy the wiki of a person were not run again that day: they are the ones that copied the two wikis below, before the deletion.

*   **It never opens the folder.** It copies the folder to a folder of temporary files and opens the copy, and refuses a folder whose list of files changed while it was copied. Stop the Node server first all the same, if one still runs.
*   **It refuses a database that holds a row,** in any table but the list of migrations. It never deletes and never replaces.
*   **It copies in one transaction,** table by table, the tables that others refer to first: every value as PostgreSQL writes it, and the bytes of a vector as bytes. Each identity goes on from where it was, never before the highest number of its table.
*   **It compares before it keeps anything:** the count of the rows of every table and a checksum of them, in both. When one differs the transaction is taken back.
*   **It prints** the tables with their rows, and never the address of the database.

Its test, `tools/pglite-to-postgres-test.mjs` in the same checkout, makes a wiki with the code of the Node server (the example, an owner with a password and a session, a comment with its answer, a highlight, a favorite, a count of reads, two settings, a moment with microseconds, a vector of every byte there is, and an identity that is ahead of its rows), copies it, and reads the copy with the same code. It was not part of `pnpm check`.

Two wikis were copied on 2026-12-25 and opened with the Rust server in its image:

*   **A copy of the example that the owner uses,** `data/example/db`, taken while its server ran and compared with the original file by file. The tool copied 111 rows of 27 tables in 0.9 seconds. The Rust server took it for the example by what it holds, and its addresses were compared with the folder: 13 documents with their content, title, kind and revision, 15 revisions, 5 changes, 2 people, no comment, no highlight, no setting. Nothing differed. That wiki has no session and no password, so the next one was made.
*   **A wiki made for the test** by the Node server on PGlite: an owner with an email and a password, an editor with a token, two documents with three revisions, two comments, a highlight, a favorite, a menu and a name. 36 rows of 27 tables. On the Rust server the cookie that the Node server had given still opened the wiki as the owner, the password signed in and a wrong one was refused with 401, the token of the editor worked, and the documents, the history, the comments, the highlight, the favorite, the settings and the search answered what was written. A change written there with the old cookie got the next number.

### What changed from the Node server

**What a person who ran the Node server meets.**

*   **A PostgreSQL is required.** The Node server started with nothing but Node, and kept the wiki in a PGlite inside its own process. This server needs Docker or a PostgreSQL, and Rust with a C compiler to be built.
*   **The example is in a database,** the one that `pnpm example` starts, and not in `data/example/db`. The server marks that database, and refuses `--example` on one that holds another wiki.
*   **`node apps/server/src/main.ts` is `wiki-pp`,** with the same flags and one more, `--health`.
*   **The screens and the data are found from the folder where the server starts,** or from `WIKI_WEB` and `WIKI_DATA`, and not from the place of the program.
*   **The days and the moments are in UTC:** the day under the title of a public page, the times of the files of an export, and a `since` without a zone in `recent_changes`. The Node server used the time zone of its machine. In a container the two are the same.
*   **Certificates:** those of Mozilla, compiled in. `NODE_EXTRA_CA_CERTS` and the certificates of the system are not read.
*   **`SMTP_URL`** takes six options and refuses the others, where `nodemailer` obeyed many more. An address that is not `smtp://` or `smtps://` no longer stops the server, and no longer puts its password in the log.
*   **A diagram of any kind written in the text of a page is drawn.** The Node server drew a block named `mermaid` and showed the others as code.
*   **Limits that the Node server did not have:** of the interpreter, of the answers of other servers, of the depth of a body, and eight messages at a time to one address of a webhook.
*   **Gone with it:** `pnpm server`, which started the server again after a change to its source; `pnpm compare`; the scripts that wrote the fixtures; the copy of a wiki kept in PGlite; and the folders `TMP` and `TEMP` for the build of a story, which is in `TMPDIR` or `/tmp`.

**The whole list.** It was written while both servers ran, one group after each module, and was last held against `pnpm compare` on 2026-12-25, the day the Node server was removed. It is kept as it was written, in the present tense of that day: where it says that the Node server does a thing, the Node server did it, and the commands that it names left with the Node server. Where it says "the same in both, and ported as it is", this server did it on that day too. With the Node server gone, nothing holds this server to a wrong answer, and some of those were corrected on 2026-12-26: a path with the character U+0000 and an address with a wrong escape are refused ([addresses](#addresses)), `&constructor;` stays as it is written in the text that a passage is found in ([what it is](#what-it-is)), a start on a port that is taken makes no owner ([how it ends](#what-the-server-says-and-how-it-ends)), and `GET /api/upkeep` tells the owner alone why a part of the installation failed and names no path inside a closed folder ([what it is](#what-it-is)). What this server still does is in [limits and known defects](#limits-and-known-defects).

*   A group asked with a member number too large for PostgreSQL is an error 500 in both. The Node server takes a number of a group before it fails, and the Rust one does not, so the next group has another number.
*   Hono looks for an address after `decodeURI`, which undoes every escape but those of the marks that divide an address. The Rust server undoes the escapes of letters, digits and plain marks before it looks, which is what finding an address needs, so `/api/%61ccess` is `/api/access` in both. An address with an escaped `%`, such as `%2561`, was not compared.
*   The QR code of the second factor is a valid code of the same address, but not the same pattern of modules: the two libraries do not draw it the same way.
*   A YAML error in the front matter has another text after `The front matter does not parse:`. Five tags of YAML, `!!binary`, `!!timestamp`, `!!set`, `!!omap` and `!!pairs`, are not read as the Node library reads them.
*   The export keeps the time of each file in UTC. The Node server keeps the time of the clock on the wall of its machine, since a zip has no time zone. The two are the same in a container, whose clock is in UTC. The compressed bytes of an entry are not the same either: `fflate` and `flate2` compress with different programs, and both give back the same file.
*   An export past what a zip of this kind holds, 4 GiB or 65,535 files, is an error 500 in the Rust server. As its code reads, `fflate` writes an archive that does not open. Neither was run.
*   The Rust server ends a build of a story that takes too long or says too much with SIGKILL, where Node sends SIGTERM. The answer is the same.
*   **`GET /logo` while the storage of files fails.** A browser that sends the tag of the current logo is answered 304 by the Rust server, which no longer reads the image to say that it did not change. The Node server reads it, fails, and answers 404. A browser without the logo is answered 404 by both. It was not run with a storage that fails.
*   When the folder of the built stories cannot be made, the Node server does not start, as its code reads, and the Rust server starts and answers 500 to a story that is built. The Rust server makes the folder again when it was deleted while the server ran. Neither was run.
*   The folder of a build is in `TMPDIR` or `/tmp`. Node also reads `TMP` and `TEMP`.
*   A file of a story whose path has a `..` in it is refused by the Rust server with an error 500, and the Node server writes it where the path leads. The only caller gives paths that stay inside the folder of the story, so no story of today shows the difference: the Rust server holds the rule where the file is written, for a caller that comes later.
*   What the command line of chart++ says is read as UTF-8, and cut at 4 MiB on each output. Where the cut falls inside a letter outside ASCII, the two servers may keep a different last letter. It was compared with a text in ASCII only.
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

*   **What the other server sees.** The `fetch` of Node adds headers by itself: `accept-language`, `sec-fetch-mode`, `accept-encoding`, and `user-agent: node`, or `jose/v6.3.1` when it asks for the keys of an identity provider. The Rust server sends `user-agent: wiki-pp` and `accept: */*` where a module names none, and asks for no compression. What a module names itself is the same in both: the signature of a webhook, the form and the secret that go to an identity provider, the headers that S3 signs.
*   **The size of an answer.** The Node server reads an answer whatever its size. The Rust server reads at most 32 MiB of Crossref, 64 MiB of a file of the bucket and of a model, and 1 MiB of an identity provider, and fails as for an answer that did not come. Of what the bucket says when it refuses a write, it reads 64 KiB. It reads nothing of the answer to a webhook, as the Node server.
*   **The time of the bucket.** `store.ts` sets no limit. The Rust server waits 300 seconds for a file.
*   **The certificates.** The Node server trusts the certificates of Node and those of `NODE_EXTRA_CA_CERTS`. The Rust server trusts the certificates of Mozilla that are compiled in, and no variable adds one: a provider, a model or a bucket with a certificate of a private authority is not reached over HTTPS yet.
*   **`FILES_URL` that is not an address.** The Node server does not start. The Rust server starts, says so in its first lines, and fails each time a file is kept or read. With `--files-to-storage` it ends with an error and the sentence `FILES_URL is not an address: the storage of files cannot be asked.`
*   **The words of some failures in the log,** which never leave the server: a body that is not JSON (the reader of each language says why in its own words, and an end that comes too soon has the words of Node in both), a connection that fails for another reason than refused, not found or too slow, and a token that `jose` refuses with a part of the token in the message, which the Rust server leaves out.
*   **A key of an identity provider.** Both refuse an RSA key under 2048 bits. The Rust server also refuses one over 8192 bits. It refuses a key that has a member `d` or `priv` whatever its value, where `jose` first looks at whether the value is empty: this was read in `jose`, not compared.
*   **A passage of the search by meaning that is cut inside a character of two units** (an emoji, at the cut) goes to the model with a lone half in Node and with U+FFFD in Rust. The database holds U+FFFD in both.
*   **How many messages go to one address at once.** The Node server sends a message for each change as soon as the change is published, however many are on their way. The Rust server keeps at most eight with one address and lets the others wait, so an address that does not answer holds eight connections and not one for each change. The messages and their tries are the same. The test that the owner asks for does not wait.
*   **A burst of changes and the search by meaning.** The Node server looks for documents without vectors once for each publication. The Rust server lets one reading wait behind the one that runs, and a page that changed many times meanwhile goes to the model once. The passages that are kept in the end are the same.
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
*   **A burst of changes.** The Node server starts a copy for each publication, and each one asks git where the folder is and which revision has a commit, also when the copy before it wrote everything. The Rust server lets one copy wait behind the one that runs. The commits are the same. The commands of git are the same when a change comes after the copy of the one before it, which is how `node tools/compare/mirror.mjs` compares them; in a burst the Rust server runs fewer.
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
*   **Not compared:** `store` has no file in `tools/compare/requests/`, since it needs a bucket: `tests/store.rs` runs the five tests of `store.test.ts` against a bucket on the machine of the test. An export is compared by what it holds, each entry with the fingerprint of its bytes, and not byte for byte ([above](#what-changed-from-the-node-server)).

The writing of a change adds these. The rows that a change leaves are the same in both ([what a publication writes](#what-a-publication-writes)).

*   **The statements.** The Rust server reads what a change names and writes each table once. The Node server reads every document and every link, and writes row by row. `pnpm compare links` and `tests/writes.rs` compare the rows.
*   **Migration 14** adds five indexes that only the Rust server asks for. Both servers have it in their list, so either one adds them, and the Node server pays to keep them.
*   **Links that a hand wrote in the database.** The Node server finds every link of the wiki again at each publication, so a link whose row was changed outside the servers is set right by the next change. The Rust server finds again only the links that the change can move. While both write one database, a publication of the Node server still sets every link right. Read in the code, not run.
*   **A change that is examined once.** When no revision was written while a change waited for the lock, the Rust server does not examine it a second time, so its stories are built once and its diagrams checked once. A story that builds within its limit of time the first time and not the second is published by the Rust server and refused by the Node server. Not run.
*   **A change that is refused because two of its documents end at one path.** Which of the two a link or a file of a story of that same change finds is decided by the numbers of the documents in the Rust server, with the documents of the change last, and by the order in which PostgreSQL reads them in the Node server. The change is refused in both and nothing is written. Read in the code: no request file shows it.
*   **The notices of one change** are one statement in the Rust server. If the database refuses one, none is written, where the Node server keeps the ones before it. The change is saved in both.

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
*   **Not compared:** a request whose `Content-Length` is not a number, or that names two. The server of HTTP of each side answers it before the module sees it, as the code reads: it was not run. What the client of the SDK and Claude Code got was read from the Rust server alone ([the layer for agents](#how-it-was-shown-to-answer-as-the-node-server-did)).

The favorites, the readings and the settings add these.

*   **An outside address of the menu whose host has a label that starts with `xn--` and is not Punycode,** such as `https://xn--a.com/`. Node 26.13.1 keeps the address as it is written. The `url` crate refuses it, since the label does not decode to a name that a host may have, so the Rust server answers 400 with `... is not an address.` Found by `pnpm compare settings`. Then 61,575 addresses with hostile hosts, ports, paths and users were given to a copy of `outside` of `settings.ts` and to its port: the 8,280 that the two read differently all have such a label, and a label that is Punycode is read the same by both. A link that the Node server kept is shown by the Rust server as it is kept, as its code reads. The request file has no such host.
*   **A number of the logo that the wiki does not write.** The table keeps the number of the document as text. `settings.ts` reads it with `Number()`, and the Rust server as a whole number of 32 bits: a text such as `1e1` or `12.5`, which only a hand in the database writes, is a logo in one server and none in the other. Read in the code, not run.
*   **Compared:** what `/api/me`, `/api/sign-in`, `/api/document` and `/api/upkeep` show of these modules, by `pnpm compare shell`. The request files of the three modules also compare the rows: `tools/compare/kept.mjs` reads the tables `reads` and `settings` of the server that was asked, for the count of each document, and the name, the logo and the menu as they are kept. The bytes and the `ETag` of the logo are compared by their fingerprint. A count after half an hour, after thirty days and after four hundred needs a clock that moves, and is in `tests/reads.rs` only.

The addresses of `shell` and the start of the program add these. `pnpm compare shell`, `shell-installed` and `routes` found no difference in an answer: 950, 69 and the requests of every address of `app.ts`.

*   **Where the example is kept.** With `--example` the Node server keeps the wiki in a PGlite inside `data/example/db` and does not read `DATABASE_URL`. The Rust server fills the database of `DATABASE_URL` ([the flags](#the-flags)). The documents, the proposal and the lines that the server prints are the same.
*   **The mark of the example.** The Rust server writes the row `example` in the table `settings` of a database that it filled with the example, and does not start with `--example` on a database that holds another wiki. The Node server writes no such row and reads none: it reads the settings by their names. It has no need of the rule, since its example is never in the database of `DATABASE_URL`.
*   **`--health`** is a flag of the Rust server only ([the flags](#the-flags)). The image of the Node server asks `/health` with a line of Node.
*   **Asked to stop before it listens,** the Rust server ends with 1 and one sentence ([how it ends](#what-the-server-says-and-how-it-ends)). What the Node server does then was not run.
*   **A `PORT` that is not a port,** such as `abc`, `70000` or `-1`. The Node server ends with the error of Node and its stack. The Rust server ends with one sentence that names the value. Both end with 1.
*   **`--files-to-storage` with no bucket named.** Both end with 1 and say `The wiki has no storage of files. Set FILES_URL, FILES_KEY_ID and FILES_SECRET.` The Node server prints the error with its stack, and the Rust server the sentence alone.
*   **The folder of the screens.** The Node server sends the screens from `apps/web/dist` beside its own file. The Rust server reads `WIKI_WEB`, or `apps/web/dist` in the folder where it was started ([build, run and test](#build-run-and-test)).
*   **The same in both, and ported as it is.** `GET /api/upkeep` shows every person and agent who signed in why the mirror, the search by meaning and the email fail, in the words of the failure: the folder of the mirror on the disk of the server, and the host and the port of the model. Its list of what is linked and not written names a target inside a closed folder to someone who does not read that folder, as a page that nobody wrote. `GET /api/sign-in` gives the name and the logo of a wiki that is not public to anyone, which is what the page of the sign-in shows. When the port is taken at the first start, the owner is made and the address to sign in is never printed. A path with `%00` is an error 500. Each was run in both.
*   **A request that is refused before its body is read, while the client still writes it.** The guard answers 401 or 403, the limit 400, and an address that does not exist 404, without reading the body, and the connection is closed. A client that is still writing a large body then fails to write, in both servers. Run on 2026-12-24 over a real connection, 20 times for each of seven requests with a body of 2 to 25 MiB, `POST /mcp` with no token among them: the write broke every time but once in the Node server and every time in the Rust server, and the client that went on to read got the refusal every time from both. `mcp.rs` reads the rest of a body that the transport refuses for its headers, since the SDK of the Node server reads it there. Nothing else does, as in the Node server.
*   **Not compared:** the lines of the start and the codes of the end are not in `pnpm compare`. They were compared by hand on 2026-12-24, for a first start, a second one, `--sign-in`, `--new-owner-address`, `--example --sign-in` and a port that is taken, and `tests/main.rs` holds what the Rust server prints.
