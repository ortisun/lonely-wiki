# wiki++

Every implementation change must update the relevant Markdown documentation under `docs/` in the same pull request. Include the steps to use or verify the change and any affected defaults, permissions or migration steps. A changelog entry alone is insufficient. See [docs/documentation.md](docs/documentation.md).

A wiki with versions, linked subjects, diagrams and a layer for agents. Start with `README.md` and `docs/architecture.md`.

*   `pnpm check` before a commit. `pnpm example` shows the result with real content, in a PostgreSQL of its own that it starts in Docker.
*   Gitflow and Conventional Commits, as in chart++: work on `feature/<subject>` from `develop`, merge with `--no-ff`, never commit to `main` or `develop` directly. The owner cuts releases. No `Co-Authored-By` and no attribution line.
*   The server is one program in Rust, in `crates/` ([decision record 12](docs/decisions/0012-the-server-is-written-in-rust.md)). `docs/server-in-rust.md` is its page: how it is built, run and tested, what it keeps in memory, what it costs, and its known defects. The screens are in `apps/web`.
*   Only `crates/server/src/wiki/` writes documents. The screens and the tools for agents call the same methods, so a rule holds for both.
*   A published migration in `crates/server/src/migrations.rs` is never edited. Add another at the end, and add it to `fixtures/server/migrations.json` with `UPDATE_FIXTURES=1 cargo test -p wiki-pp-server --test migrations the_published`: a test fails when a published one changes.
*   A rule that reads a document exists twice, in `crates/core` for the server and in `packages/core` for the screens. Change both: the tests of both read the cases of `fixtures/core/`, which the test of `packages/core` writes with `UPDATE_FIXTURES=1`.
*   Every new kind of document needs: its extraction in `crates/core/src/extract.rs` and in `packages/core/src/extract.ts`, its view, its editor or text, its blank template, and its guide in `crates/server/src/guides/texts.rs` with an example that the tests check.
*   The other fixtures (`fixtures/server/`, `fixtures/markdown/`, `crates/server/tests/node/`) hold what the Node server answered before it was removed. A test that fails against one shows a change of behavior: when the change is meant, change the expected answer in the file, in the same commit. `node tools/fixtures/engine.mjs` writes `fixtures/engine/` again after a library of `packages/engine` changes.
*   A tool for agents is added in `crates/server/src/mcp/tools.rs`, in the table of `docs/agents.md`, and in a skill of `agent-kit/`: the test of the kit (`crates/server/tests/agent_kit.rs`) refuses a tool that no skill uses.
*   Nothing loads from another server. A library that does so is configured or patched at the build.
*   Only permissive licenses. Never GPL or AGPL code; Wiki.js is AGPL, so nothing is copied from it.
*   A change that people see updates `docs/` in the same branch. Plain words, no em dash.
