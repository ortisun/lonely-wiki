# Direct collaboration on 2026-12-28

- [x] Open the ordinary document to see participants and pointers on text and charts.
- [x] Keep readers and editors separate. Check permissions and revocation over WebSocket.
- [x] Follow a pointer across a long page and in the visual editor. Test shared typing,
  undo, hiding presence, reload, a 390px screen and two different preview widths.
- [x] Check direct links, inline and standalone stories. Keep old draft links working.
- [x] Run strict MkDocs and `pnpm check`. 1,345 TypeScript and 941 Rust tests passed.
  The existing timing measurement was ignored.

# Room acceptance checklist

- [x] 1. Create and invite. Verify membership, roles and closed folders in server tests.
- [x] 2. Persist and synchronize after 1. Verify concurrent edits and replay against PostgreSQL.
- [x] 3. Add draft and conversation UI after 2. Verify two independent sessions and reconnect.
- [x] 4. Preview and review after 2. Verify one proposal per snapshot and rejection recovery.
- [x] 5. Add the optional shared assistant after 3 and 4. Test stale responses and disabled AI.
- [x] 6. Check the browser rehearsal and document actual limits. Run pnpm check and strict MkDocs.

## Checks on 2026-12-28

- `pnpm check` with the chart++ executable configured passed 1,343 TypeScript tests
  and 939 Rust tests. The existing timing measurement was ignored.
- `site/.venv/bin/mkdocs build --strict` passed. The room guide includes a screenshot
  of the two-account Portuguese rehearsal.
- Two separate Chrome contexts edited a draft simultaneously and offline, reconnected,
  played an inline scene, followed a participant, reloaded and submitted for review.
  The standalone story and discussion reopened after restarting the server.
- Model requests used a simulated provider. See the guide for the remaining design targets.
