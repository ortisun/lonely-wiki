# 12. The server is written in Rust

Accepted on 2026-12-24. The owner asked for the server to be replaced by one written in Rust, for speed and for the use of fewer resources.

Carried out on 2026-12-25: the Node server was removed, and the Rust server is the one that runs the wiki. [The server](../server-in-rust.md#how-it-replaced-the-node-server) says what was measured, what stayed and how to go back.

**Before.** The server is a Node program in TypeScript, in `apps/server`: Hono for the addresses, PostgreSQL when `DATABASE_URL` is set and PGlite, the same PostgreSQL compiled to WebAssembly, when it is not. It was measured on 2026-12-24, on an Apple M3 Max with Node 26.13, with the example of 15 documents, 32 requests at once, signed in as the owner:

| What | With PGlite, in the process | With PostgreSQL 17 beside it |
|---|---|---|
| Memory of the process, idle after a start | 768 to 1,167 MiB | 608 MiB |
| Memory of the process after the requests below | 919 MiB | 737 MiB |
| First start, until `/health` answers | 4.0 s, the example written | 1.5 s, the example written |
| `/health` | 9,712 a second | 9,284 a second |
| Read a page, `/api/document` | 471 a second, half within 66 ms | 497 a second, half within 65 ms |
| Search, `/api/search` | 797 a second, half within 40 ms | 852 a second, half within 36 ms |
| List the documents | 1,336 a second | 1,436 a second |
| The graph | 1,301 a second | 1,346 a second |
| The history of a page | 1,045 a second | 1,111 a second |

PostgreSQL itself, in its container, held 102 MiB. So the program takes six to eleven times the memory of its database, before anyone reads a page, and it answers a page on one processor however many the machine has. The smallest servers that are rented have 1 GiB of memory.

**Now.** The server is one program written in Rust, `lonely-wiki`, built from two crates: `crates/core`, the rules that read a document and do nothing else, and `crates/server`, everything that touches the database, the network and the disk. What stays as it is:

*   **The screens.** `apps/web` is not changed by this decision. The addresses under `/api`, what they take and what they answer stay the same, so the screens do not know which server answers.
*   **The database.** The same PostgreSQL, the same tables, and the same list of migrations with the same numbers, so a database that the Node server made opens with the Rust one.
*   **The tools for agents.** `/mcp` offers the same tools with the same names and answers, and `agent-kit/` is not changed.
*   **The rules.** Only one module writes documents. Nothing loads from another server. Only permissive licenses, checked by `cargo deny`.

What changes for a person who runs the wiki:

*   **PostgreSQL is always beside the wiki.** PGlite is a WebAssembly program and has no place in a Rust server, so `DATABASE_URL` is no longer a choice. `deploy/compose.yml` already starts the database. On a person's own computer, one command starts a PostgreSQL in a container for the wiki to use.
*   **Node is not needed to run the wiki.** It is still needed to build the screens.

**How the change is made.** The Node server keeps running until the Rust one passes the same tests, and then it is removed. The work goes module by module, each in its own branch, each with the tests of that module written again in Rust. [The server in Rust](../server-in-rust.md) says what is built, and it is the page to read for the state of the work. While both servers exist, the same requests are sent to both and the answers are compared.

**Why Rust, and what it should give.** A Rust program holds what it uses and nothing else: no engine that compiles the program as it runs, and no collector of memory that waits to give memory back. The same wiki should hold tens of MiB where the Node one holds hundreds, start in a fraction of a second, and answer on every processor of the machine. The compiler of lonely-chart is already Rust, so the two products share a language, its tools and its checks. The figures above are measured again when the Rust server is whole, and the result is written here and in the architecture page, whatever it is.

**What it costs.** Every module is written twice, once in each language, until the Node server is removed: about 6,300 lines of TypeScript and 420 tests. The rules that the browser also needs, such as reading a link or finding a passage, stay in TypeScript in `packages/core` for the screens and exist in Rust in `crates/core` for the server. Cases kept in one folder are read by the tests of both, so that the two cannot come apart without a test failing. A build of the server takes minutes where the Node server needed none.

**What may be lost, and is decided when its module is reached.** Three things the Node server does with JavaScript libraries that have no equal in Rust: saying what is wrong with a Mermaid diagram before it is saved, drawing formulas with KaTeX on the server, and coloring code with highlight.js. Each is kept if it can be done without Node at run time, and otherwise moves to the browser or is dropped, and this record is amended by a new one that says which.

**What was left out.** A change of database: SQLite would use less still, but the search, the versions and every query are written for PostgreSQL, and the owner asked for the server. Rust in the browser: the screens stay in React.
