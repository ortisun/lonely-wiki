# wiki++

[Documentation](https://ortisun.github.io/wiki-pp/) · [Visual tour](https://ortisun.github.io/wiki-pp/visual-tour/) · [Kubernetes](docs/kubernetes.md) · [Contributing to the manual](docs/documentation.md)

A wiki where pages and diagrams are the same kind of thing: both have versions, both link to each other, and an agent can read and propose both.

*   **Versions.** Every save is a change with an author and a message. A page shows who created it, who edited it last and how many revisions it has. Any revision can be read, compared and restored, a deleted one too.
*   **Written together.** People who open the same page to edit write it at the same time: each one sees the words of the others as they are typed, with a cursor under each name. Saving is still a change with an author and a message.
*   **Pages in Markdown.** Tables, code colored by its language, formulas between `$`, notes at the foot with `[^1]`, tasks with `- [ ]`, and diagrams drawn where they are written. HTML in a page is shown as text.
*   **[AI assistant](docs/assistant.md).** Ask about a page or the wiki, draft Markdown and Mermaid, or organize pages into folders. Review the changes before sending a proposal. The installation chooses which models to enable.
*   **Suggestions while you write.** Beside the text of a page, the wiki lists the words that could be links, the documents close to your paragraph, and the places a reader would stumble on, such as a long sentence or a link to nothing. With `SOURCES=crossref` it also searches published papers and cites one as a note at the foot. Rules find them, not a model, and nothing changes without a press.
*   **A visual editor.** A page is written as it reads: headings, lists, tasks, tables, formulas and pictures are drawn in the text while it is typed, and a toolbar gives bold, lists, links and tables to whoever knows no Markdown. **Markdown** shows the same text as it is saved, in the same editor.
*   **[Presentation mode](docs/design.md#presentation-mode).** Choose **Present** to turn a page into slides from its headings and horizontal rules. Present images and diagrams directly. Navigate by touch or keyboard, open the overview or go full screen.
*   **Reading progress.** A page estimates the reading time from its word count. On longer pages a bar follows the text as you scroll and shows the time left. The estimate stays in the browser.
*   **Linked subjects.** `[[Page]]` links, links back, relations with a name such as `depends-on`, and a graph. A shape inside a diagram links to a page as a word does. Search the graph by title or path, open a document from its label or select its shape to explore its connections.
*   **[Move documents](docs/design.md#moving-documents).** Drag a page, diagram or attachment onto a folder or choose **Move**. Review the destination and the changes to internal references before confirming.
*   **Chart++ authoring.** [Choose an effect, shape or product mark](docs/user-guide.md#edit-a-chart-story) in a story or an embedded diagram. The new pickers require the [matching chart++ executable](docs/online.md#chart-compatibility).
*   **Living diagrams.** Stories of [chart++](https://github.com/ortisun/chart-pp), Excalidraw, draw.io, BPMN and Mermaid, each with its own editor. A diagram is a document of its own, with its versions, or is written in the text of one page, in a block named by its kind, such as ` ```excalidraw `: **Insert a diagram** draws it there without a name and without another document to save, and **Make it a document** moves it to a document of its own when a second page needs it. Mermaid 13 draws every kind of diagram it knows. A story is edited as text. The editor of a diagram opens over the page that shows it, where the page is read and where it is written.
*   **Files.** A page carries images and attachments: PDF, Word, Excel, PowerPoint, OpenDocument, CSV, text and zip. Paste a picture or drop a file in the text, and it is saved with the page, with its own versions. The words of a CSV or a text file are searched. The bytes can live in a bucket of S3 or R2.
*   **[My notes](docs/personal-notes.md).** Keep personal notes by topic, pin them and share individual notes with selected readers or everyone who can read this wiki. Each new note starts private.
*   **[Study](docs/study.md).** Keep private Zettelkasten notes, connect ideas across documents and turn questions into cards for spaced repetition. Open **Shortcuts → Study** or select a passage while reading.
*   **Highlights.** A person selects words of a page and highlights them, with a note or without one, as in a reader of books. The highlight is theirs alone, and **Notebook** lists them all, page by page, each with its note and the way to its passage, and writes them to a Markdown file. Once three people highlighted the same words, everyone sees them underlined with how many did, and never who. A comment can be about some words too, and `@` with a name tells that person.
*   **Kept true.** A page names the day by which someone reads it again. When the day passes, the page says that it may be out of date, and **Upkeep** lists it, with what nobody changed in a year. The wiki also counts how many times each document was opened, and never who opened it, so the upkeep shows what is read most and what nobody opens.
*   **Following.** A person follows a document, a folder or the whole wiki, and is told when someone else changes it or comments on it, in **Notices** and, when the installation sends email, in one message with what gathered. The author of a proposal is told what was decided.
*   **Webhooks.** The wiki tells the address of another program when a change is published or proposed, a proposal is refused or someone comments, in a signed message ([how](docs/webhooks.md)).
*   **Public or private.** People sign in with an email and a password, or with an identity provider. The owner can let anyone read without signing in.
*   **Read by search engines, by feeds and on paper.** A public wiki sends each page as HTML that needs no script, with its title, a description and its own address, lists its pages in `/sitemap.xml` and tells its last changes in a feed at `/feed.xml`. Every document prints: **Print** opens the dialog of the browser, where "Save as PDF" makes the PDF.
*   **Groups and rules.** The owner puts people and agents in groups, closes a folder or one page to all but some, and lets only some change a folder that everyone reads. The others propose there, and one of those people decides ([how](docs/sign-in.md#who-reads-and-who-changes-a-folder-or-a-page)).
*   **A second factor.** Whoever signs in with a password can add the code of an authenticator app, with recovery codes for a lost phone. The owner sees who has it on ([how](docs/sign-in.md#a-second-factor)).
*   **Its own.** The owner gives the wiki a name and a logo, which replace "wiki++" on the screens, and chooses links for **Shortcuts**. Each person keeps favorites above the document tree. A document in the folder `templates/` is a template that **New document** starts from.
*   **Agents.** A server of the Model Context Protocol with search, reading, the graph, what changed lately, and proposals. A person approves what an agent writes, except in the folders you name. A kit for Claude Code adds four skills: answer from the wiki, write in it, keep it true, and publish a story of chart++.
*   **Two languages.** The screens speak English and Brazilian Portuguese. The language of the browser chooses the first time, and each person changes it in **Your account** or on the sign-in page. A document stays in the language it was written in.

## Upgrading from lonely-wiki

The product is **wiki++**. The repository, executable, container image, package scope and MCP client name use `wiki-pp`. In an existing checkout, run `git remote set-url origin https://github.com/ortisun/wiki-pp.git`. The command for [chart++](https://github.com/ortisun/chart-pp) is `chart-pp`. The wiki also looks for the previous compiler binary when upgrading.

Keep existing database volumes, session cookies, local preferences, drafts, the identity provider client ID and webhook headers. The deployment keeps its Compose project name to reuse its volumes. Story documents and Markdown fences still use the `lonely-chart` kind and the LCL 1.0 XML namespace is unchanged. The MCP kit still reads `LONELY_WIKI_URL` and `LONELY_WIKI_TOKEN`. Existing installations can keep their telemetry service name with `OTEL_SERVICE_NAME`.

## Put it online

On a server with Docker, with HTTPS, PostgreSQL, draw.io and a backup each day: [Put the wiki online](docs/online.md). People then use it from a browser, at an address such as `https://wiki.example.com`.

## Start on your machine

Four things: Node 22.18 or later with pnpm, which build the screens; Rust 1.100, which `rustup` installs from `rust-toolchain.toml`, and a C compiler, which build the server; and Docker, or a PostgreSQL of your own, since the wiki keeps its documents in PostgreSQL.

```bash
pnpm install
pnpm example   # a wiki about card payments, in a database of its own
pnpm start     # your own wiki
```

Each builds the screens and the server, starts a PostgreSQL in Docker when it is not running ([the example and its database](docs/server-in-rust.md#the-example-and-its-database)), and prints the address to sign in. The first build takes a few minutes. Open it once; the browser remembers. To get another one, run `pnpm start --sign-in`, which also forgets the password and the second factor of the owner.

| Variable | What it does | Without it |
|---|---|---|
| `LONELY_CHART_BIN` | The command line of chart++, which checks and builds stories | Uses `data/bin/chart-pp`, then `../chart-pp/target/release/chart-pp`, when one exists. Otherwise stories are saved, unchecked, and do not play |
| `DRAWIO_URL` | A draw.io of your own, such as `http://localhost:8088` after `docker compose up -d drawio` | draw.io diagrams are saved and searched, not drawn |
| `DATABASE_URL` | The PostgreSQL that keeps the wiki. For [verified TLS](docs/online.md#postgresql-over-tls), add `?sslmode=verify-full`. A local address looks like `postgres://wiki:<password>@127.0.0.1:5432/wiki`. The server does not start without one | `pnpm start` starts one in Docker, the container `lonely-wiki-db` on `127.0.0.1:54332`, and gives its address to the server. `pnpm example` never reads this variable: the example has a container of its own, or the database of `EXAMPLE_DATABASE_URL` |
| `STATEMENT_TIMEOUT_SECONDS` | How long PostgreSQL runs one statement of the wiki before it cuts it, in seconds, which may have a fraction. The request that asked is answered with an error and the others go on. `0` is no limit. The migrations of a start and `--files-to-storage` have none ([the server](docs/server-in-rust.md#a-statement-has-a-limit-of-time)) | 30 |
| `FILES_URL`, `FILES_KEY_ID`, `FILES_SECRET` | A bucket of S3, Cloudflare R2, Backblaze B2, MinIO or another service of the same language, for the bytes of images and files: the address that reaches the bucket, such as `https://<account>.r2.cloudflarestorage.com/wiki`, and a key that reads and writes it. `FILES_REGION` is the region, `auto` when absent. [Keep the files in a bucket](docs/online.md#keep-the-files-in-a-bucket) | Images and files are in the database |
| `WIKI_MIRROR` | A folder of its own, where each published change becomes a commit of git with its author and its day. `WIKI_MIRROR_PUSH=1` also pushes to the remote `origin` you give that folder. Git runs without the secrets of the wiki (`DATABASE_URL`, `SMTP_URL`, `FILES_SECRET`, `OIDC_CLIENT_SECRET`, `EMBEDDINGS_KEY`) | No mirror |
| `WIKI_ANONYMOUS_ENABLED` | Set to `1` for [public reading](docs/sign-in.md#without-signing-in), including the feed and sitemap, or `0` to require sign-in | Private on a new wiki. **Access → Visitors** shares the saved choice |
| `WIKI_MCP_ENABLED` | Set to `1` to serve [MCP for agents](docs/agents.md) at `/mcp`, or `0` to turn it off | On |
| `WIKI_CHAT_ENABLED` | Set to `1` to show [chat](docs/assistant.md) to authors, or `0` to disable the button and the chat API | On when at least one model is configured |
| `WIKI_AI_MASTER_KEY` | A Base64-encoded 32-byte installation key for [credentials saved in the admin panel](docs/assistant.md#manage-models-and-credentials) | Keys supplied through the environment still work. Saving new keys in the panel is disabled |
| `WIKI_AI_*` | [Models for the AI assistant](docs/assistant.md#configure-a-model) | Off until configured |
| `EMBEDDINGS_URL`, `EMBEDDINGS_MODEL` | Search by meaning, with a model behind the address of OpenAI's format, such as `http://localhost:11434/v1` and `bge-m3` in Ollama. `EMBEDDINGS_KEY` goes as the key. **The text of every document goes to that address** | Search by words, and no text leaves the wiki |
| `IAM_PROVIDER`, `HODOR_ISSUER` | Select [Hodor](https://ortisun.github.io/hodor/), [SAML 2.0 or LDAP](docs/sign-in.md#saml-20-and-ldap), Keycloak, Firebase, a generic OIDC issuer or local accounts. [Set up sign-in](docs/sign-in.md#with-an-identity-provider) | [Hodor](https://ortisun.github.io/hodor/) when configured, local bootstrap before a tenant is supplied |
| `OTEL_EXPORTER_OTLP_ENDPOINT` | [Export logs, metrics and traces](docs/telemetry.md) over OTLP/HTTP | Off |
| `IAM_API_AUDIENCE`, `IAM_API_ISSUER` | [Authorize API requests](docs/sign-in.md#authorize-api-requests-separately) with an audience and scopes | External API tokens are off |
| `SMTP_URL`, `MAIL_FROM` | The server that sends the email of the wiki, such as `smtps://user:password@mail.example.com`, and who it comes from, such as `Wiki <wiki@example.com>`. The wiki then writes to whoever follows something, sends the address of a new person, and lets someone who forgot the password ask for a new address. `MAIL_WAIT_MINUTES` is how long a notice waits for others before the message, 5 when absent | The wiki sends no email. Notices are read in the wiki, and the owner gives each address by hand |
| `SOURCES` | `crossref` lets whoever writes a page search published papers at Crossref and cite them. The words of each search leave the wiki, and nothing else does | off |
| `POPULAR_HIGHLIGHTS` | How many people must highlight the same words for everyone to see them underlined. Never fewer than 2 | 3 |
| `WIKI_URL` | The address of the wiki as a browser opens it. The identity provider sends people back to it, and a public wiki writes it in the canonical address of each page, in the sitemap and in the feed | `http://` with `HOST` and `PORT` |
| `HOST`, `PORT` | Where it listens | `127.0.0.1`, `4780` |
| `WIKI_DATA`, `WIKI_OWNER` | The folder of the data, where the built stories are kept, and the name of the first person | `data` in the folder where the server is started, and `owner` |
| `WIKI_WEB` | The folder of the built screens, for a server that is not started at the root of the repository | `apps/web/dist` in the folder where the server is started |

To open it to other machines, [put it online](docs/online.md). Without HTTPS the passwords and the tokens would travel in the open.

## Manage features

[Guia de administração em português](docs/administracao.pt-BR.md)

The first start creates an administrator with the owner role. `WIKI_OWNER` sets the name of that account. Follow the sign-in link in the first startup log, register your email and set a password. Keep the link private.

In **Administration → Features and AI**, choose who can read without signing in, whether agents can use MCP, and whether authors can use chat. Choose a provider, model and response limits there too. Saved choices apply to new requests on every server using that database. Each feature can return independently to the installation default. [Manage models and credentials](docs/assistant.md#manage-models-and-credentials).

## Connect an agent

MCP and chat run independently. To allow external agents without the chat button, set `WIKI_MCP_ENABLED=1` and `WIKI_CHAT_ENABLED=0` in the server environment. Restart the server or recreate the wiki container after a change. All three feature switches accept `1`, `true`, `on` and `0`, `false`, `off`. Blank values use the defaults. An unrecognized value disables that feature and prints a warning at startup.

In **Access**, give access to an agent. The wiki shows the command for Claude Code once:

```bash
claude mcp add --transport http wiki-pp http://127.0.0.1:4780/mcp --header "Authorization: Bearer <token>"
```

With the kit, the agent also gets the skills that say how to use the tools, and the token stays in the environment:

```bash
export LONELY_WIKI_TOKEN=<token>
claude --plugin-dir agent-kit
```

[The layer for agents](docs/agents.md) lists the tools, what an agent may do, and a worked example. [The kit](agent-kit/README.md) says what each skill is for.

## Work on it

`pnpm check` runs the types, the tests and the build of the screens, and then the checks of the server: `cargo fmt`, `cargo clippy`, `cargo test` and `cargo deny`. Besides what a start needs, it needs [`cargo-deny`](https://github.com/EmbarkStudios/cargo-deny), and Docker, where it starts a PostgreSQL for the tests, or a PostgreSQL of your own in `TEST_DATABASE_URL`. `tools/linux/check.sh` runs the same checks on Linux, in a container.

The screens are in `apps/web`, in TypeScript, and the server is in `crates/`, in Rust. `cargo run -p wiki-pp-server` starts the server alone, on the database of `DATABASE_URL`, and `pnpm web` starts the screens with their changes shown as they are saved. [The architecture](docs/architecture.md) says where things are, [the server](docs/server-in-rust.md) says how the server is built, run and tested and what it costs, [how the wiki looks](docs/design.md) gives the rules of the screens, [the roadmap](docs/roadmap.md) says what comes next, and `docs/decisions/` says why.

## License

MIT. The dependencies are under permissive licenses. One has a condition: the mark of bpmn.io must stay visible on every BPMN diagram ([decision 4](docs/decisions/0004-diagrams.md)).
