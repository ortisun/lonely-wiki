# Shared authoring in wiki++

Start with existing Markdown pages and chart++ stories. Keep the local Studio and ordinary
edit sessions unchanged. The [proposal](../docs/shared-authoring.md) defines the rehearsal.

1. Start an isolated room from a saved revision. Enforce document visibility and explicit
   membership at every request. Use PostgreSQL for durable Yjs snapshots, roles and discussion.
2. Exchange Yjs updates over authenticated HTTP with a short refresh interval. Serialize
   updates per room, acknowledge after commit and keep transient cursor data out of drafts.
   Check concurrent writes, revoked access, restart and replay before connecting the editor.
3. Offer a dedicated editor, conversation, links to a passage or scene and a story preview.
   Reuse the wiki compiler. Avoid sending unpublished content into public caches.
4. Confirm the exact draft as one normal proposal inside the wiki transaction. Require a
   new comparison if the draft or published version changes. Check repeated submissions.
5. Add an explicit assistant action with a bounded context and a human decision. Recheck
   permission at completion and never apply an old suggestion to newer text.
6. Run focused integration tests and a two-browser rehearsal, then the repository checks.
   Verify ordinary editing and private conversations still work. Document deployment limits.

The highest risks are mixing room drafts with public data and acknowledging a save before
it commits. Use separate storage and fail closed. Keep migrations additive. Release the
independent chart++ team client separately following design 31 in its own repository.
