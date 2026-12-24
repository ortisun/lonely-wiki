# lonely-wiki

A wiki with versions, linked subjects, diagrams and a layer for agents. Start with `README.md` and `docs/architecture.md`.

*   `pnpm check` before a commit. `pnpm example` shows the result with real content.
*   Gitflow and Conventional Commits, as in lonely-chart: work on `feature/<subject>` from `develop`, merge with `--no-ff`, never commit to `main` or `develop` directly. The owner cuts releases. No `Co-Authored-By` and no attribution line.
*   Only `apps/server/src/wiki.ts` writes documents. The screens and the tools for agents call the same methods, so a rule holds for both.
*   A published migration in `db.ts` is never edited. Add another, and add the same one to `crates/server/src/migrations.rs`: a test fails when the two lists differ.
*   The server is being written again in Rust, in `crates/` ([decision record 12](docs/decisions/0012-the-server-is-written-in-rust.md)). `docs/server-in-rust.md` says what is ported and how the rest is. Until the Node server is removed, a change of behavior is made in both, and `pnpm compare` shows where they differ.
*   Every new kind of document needs: its extraction in `packages/core/src/extract.ts`, its view, its editor or text, its blank template, and its guide in `guides.ts` with an example that the tests check. After a change to `guides.ts`, `node tools/guides.mjs` writes the same guides for the Rust server: a test fails when it was not run.
*   A tool for agents is added in `apps/server/src/mcp.ts`, in the table of `docs/agents.md`, and in a skill of `agent-kit/`: the test of the kit refuses a tool that no skill uses.
*   Nothing loads from another server. A library that does so is configured or patched at the build.
*   Only permissive licenses. Never GPL or AGPL code; Wiki.js is AGPL, so nothing is copied from it.
*   A change that people see updates `docs/` in the same branch. Plain words, no em dash.
