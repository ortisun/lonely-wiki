# 2. The database holds the documents and their versions

Accepted by the owner on 2026-12-15. The first proposal was a git repository as the source of truth; the owner chose the version control of Wiki.js instead.

Every save adds immutable revisions to PostgreSQL. A change groups the edits that belong together, and is published or proposed. Without a server, PGlite runs the same PostgreSQL inside the process, so there is one dialect and nothing to install.

**Why.** History, comparison and restoring belong to each page, in the screens, for people who do not use git. One transaction changes the text, the links and the search together. A proposal is a row that waits, not a branch.

**What it costs.** The documents are not files on the disk. Since 2026-12-16 a mirror in git holds them as files with their history, as a copy and not as the source. Since 2026-12-25 the wiki has no PGlite: its server is written in Rust and a PostgreSQL is always beside it ([decision 12](0012-the-server-is-written-in-rust.md)).
