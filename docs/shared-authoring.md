# Work together on a wiki page or chart++ story

Open a saved page or chart++ story. People signed in on the same version see one
another’s names and pointers automatically. Use **Copy link** to share the page
address. The link keeps the wiki’s existing permissions. Public visitors and agents
do not join.

![A named pointer on the text of a published wiki page in Portuguese.](assets/tour/live-page.jpg)

## Read or edit together

1. Open the same page in two accounts. Move over the text and click. The other
   person sees your name, pointer and a brief ring. A click on a link still opens it.
   On a chart, select the same scene. Each browser controls its own playback.
2. Select someone’s name to follow their pointer. The page scrolls to their next
   paragraph, drawing or line of source. Select the name again to stop.
3. Choose **Edit** to work on the text together. **Copy link** in the editor
   copies the editing address. Use the visual editor, Markdown or the chart++
   source. Writers see one another’s typing, selections and pointers. The preview
   shows pointers over rendered paragraphs and drawings when both have it open.
4. Publishing or proposing a change still requires the usual permissions.
   Readers stay on the published version. They do not see the editor’s presence or
   unpublished changes. Reload an older reading tab after a new version is published.

## Control presence

**Live pointers** starts on. Selecting it disconnects pointer sharing and hides
your name from the live reader list. **Pointers off** reconnects it. The browser
remembers your choice for ordinary pages and editors. The coediting session still
identifies writers and shares their text cursors. Private notes, review forms and the
discussion are outside the pointer surface. Presence is transient and adds no
reading history. In full-screen playback the pointer overlay stays outside the player.

In a single wiki process, the WebSocket endpoints
`/api/live/read/{revision}/pointers` and `/api/live/edit/{revision}/pointers`
separate readers from editors. Allow WebSocket upgrades through the proxy.
The server checks the current document, session and folder access at connection
and every three seconds. The editor also needs the existing `/api/together`
connection. Turning off pointers leaves coediting available.

## Existing private drafts

Private draft links under `/rooms` still open. The ordinary wiki and chart++ screens
use the document directly. The rest of this guide describes the optional drafts
available at those older addresses.

Start a **room** when several people need to prepare a change before sending it for
review. A room has its own link, editable copy, discussion and optional shared assistant.
Opening the ordinary page still shows the published revision. Two different rooms on
the same page have different drafts.

![Two people rehearsing a chart++ story and discussing the handoff scene in Portuguese.](assets/tour/shared-authoring.jpg)

## Start or rejoin a room

1. Sign in as a person who can propose changes. Open `/rooms` and choose an
   existing page or chart++ story. Give the room a name and choose **Create room**.
   The starting point is the saved revision. Browser drafts stay in the ordinary editor.
2. Choose **People**, enter an existing account name, choose a role and select
   **Invite or update**. Use **Copy link** to send the address yourself. Invited
   people also find the room under **My rooms**. A link alone grants no access.
   Everyone invited can read the entire draft and its earlier discussion, including
   every inline story of a page. For a separate story open the story itself first.
3. Write in **Source**. **Preview** shows the page or plays a story. Use the scene
   selector to rehearse a particular step. Select **Follow** or **Follow scene**
   beside a participant to follow their choice of source, preview and selected
   scene. Scrolling, play, pause, speed and zoom remain personal. Choose a tab or
   **Stop following** to explore independently.
4. Write a message to the room. Select text in the editor and choose **Pin selection**
   to attach a passage, or choose a scene to attach its identifier. An author can
   **Resolve** and **Reopen** a question. A missing or ambiguous target says
   **Target changed**. Select the new passage and post a new message to refer to it.
5. Wait for **Draft saved** before closing the browser. After a connection failure,
   keep the tab open until the pending edits reach the server. If the room has since
   closed or access changed, copy unsent text before leaving. Reopen the room after
   dealing with a refused update.
6. **Review draft** compares the whole source with the current published revision.
   If another author published meanwhile, incorporate their work manually and refresh
   the comparison. Confirming uses the entire draft shown. Describe the change and
   choose **Send for review**. Everyone can continue to discuss the frozen snapshot.
   A rejection allows another edit. Approval publishes under the normal
   [review rules](user-guide.md#publish-or-propose). For more edits start a fresh room.

| Role | What the participant can do |
|---|---|
| Observer | Read the room, play a story and follow a scene |
| Reviewer | Also post messages |
| Author | Also edit, resolve, use the assistant and submit a proposal if allowed to propose on the wiki |

The creator manages membership, can archive the room outside pending review and can
delete an archived room. Deleting a room removes its draft and messages. Proposals and
wiki history stay intact. A wiki reader invited as an author has reviewer access.
The server checks both the original path and the current document on each request.
Visitors and agent accounts cannot join.

## Point something out

**Live pointers** starts on for everyone in an open room, including observers.
Open the same draft version and view as a colleague. Move over a line of source,
a paragraph in the preview or the drawing in a chart++ player. Others see your
name next to a colored arrow. Click or tap to leave a brief ring at that spot.
Clicks still perform their normal action. The list beside the draft shows each
participant’s color, view and when they are typing in the discussion.

Choose **Live pointers** to stop sharing and hide other pointers in this tab.
Choose **Pointers off** to reconnect. Reloading restores the default. Text
selections, the participant list and typing indicators work independently.
The room sends no mouse positions from the discussion, review or membership forms.
It sends no unsent message text. A pointer disappears when its owner leaves the
work area, after five seconds of inactivity, or when its target is out of view.
The overlay sits outside the player and is hidden in full-screen playback.

To verify, use two accounts in different browsers. Resize one window, select
the same scene and point to an object. Check the name and click ring on the other
screen. Switch to source and try **Follow**, then turn off pointers in one tab.
Check that editing still works.

## Ask the group assistant

With the [assistant enabled](assistant.md#enable-or-disable-chat), an author can choose
**AI assistant**, select a model, write a request and confirm sending the **whole room
draft**, path and question. The provider receives no private chat or other room turns.
Everyone in the room sees the request, provider and result. The requester can cancel
to discard the response. An already dispatched request may still run at the provider.

Open **Review suggestion** to see changed lines. **Apply to draft** changes the draft
once. **Undo suggestion** is available until the next edit. **Decline** leaves the text
as it was. If someone changed the draft, choose **Ask again** for a fresh suggestion.
Use **Preview** to play the result before submitting. The assistant cannot publish.
A disabled provider or failed request does not prevent manual editing.

## Operation and limits

- Follow the [database upgrade and recovery plan](online.md#update). Upgrade the server and web build together. On startup PostgreSQL migrations 18
  and 19 add room data, membership, discussion and assistant metadata. Include them
  in protected database backups. No existing editor session or private conversation
  is imported. Rooms remain until the creator deletes them. No new service or key
  is required. Use the [matching chart++ executable](online.md#chart-compatibility)
  for playback and submission of a story.
- Pointer positions and clicks travel over a separate same-origin WebSocket at
  `/api/rooms/{id}/pointers`. Pass WebSocket upgrades through the proxy. The server
  keeps only short queues in memory. It checks membership and document access
  on connection and rechecks access every three seconds. Changes to membership
  or archiving disconnect the room sockets. Browsers retry while the room is open.
  A failed pointer connection leaves draft editing and discussion available.
- The single wiki process exchanges Yjs updates by authenticated HTTP, polling
  about once a second. Presence expires after eight seconds. Acknowledged updates
  survive a restart. Unsent edits need the original tab. The active view shows
  the latest 100 messages. Archives have no automatic expiration.
- The source limit is 8 MiB, the stored Yjs checkpoint limit is 16 MiB and a single
  update must fit in 3 MiB after base64 encoding. Submit up to eight chart++ stories
  in one page. The room checks every story before review. An invalid story is editable
  but cannot be submitted. Scene links recognize XML scene identifiers and conventional
  YAML scene lists with two-space indentation. Complex layouts can still be edited as text.
- A room accepts assistant drafts up to 32,000 bytes as input. The server serializes
  requests per room. Interrupted requests may require cancellation and resubmission.
  Private assistant conversations, file uploads and third-party drawing canvases stay
  outside the room.
- Verify with two accounts in separate browsers. Edit simultaneously, disconnect one,
  reconnect and reopen. Confirm that an uninvited account sees no draft and that only
  approval changes the published document.

## Original design and acceptance targets

The following design of 2026-12-28 records the target experience. The guide above
describes the delivered subset. Unread summaries, reattaching existing threads, automatic
reconciliation of a changed base, selective AI context and retaining the last successful
preview on compiler errors remain future work.

### A rehearsal before publishing

Ana wants to explain how a payment times out. The page says what happens on success.
Its chart++ story jumps straight to a receipt.

1. Ana chooses **Prepare together** on the page, names the room *Explain the timeout*
   and invites Bruno and Carla as authors. The invite lists who will see the draft and earlier
   messages. Bruno opens the link in a browser and signs in.
2. Ana edits the paragraph. Bruno opens the chart++ block beside the text and adds a
   timeout scene. Each sees the other's changes and name. Ana can keep writing while
   Bruno plays the transition twice. His playback leaves her selection alone.
3. Bruno selects the scene and asks in the room, “Should we show the retry here?”
   Ana clicks the scene link, plays that step, then replies “Yes, after the timeout.”
   She can return to her paragraph. The question stays attached to that scene.
4. Ana chooses **Ask the assistant** and asks for the retry after the timeout. Both
   see the request, the model, the proposed change and its playback. Bruno spots a
   second receipt and declines it. The draft stays intact. He asks for a correction,
   checks the new preview and applies it. They can also edit entirely by hand.
5. Both leave after **Draft saved**. Carla opens the same link the next day, reads
   the discussion and plays the current draft. She resolves the question,
   compares the full draft with the published page and chooses **Send for review**.
6. The reviewer sees the usual proposal with the text and the playable story. Approval
   publishes both in one change. The conversation stays in the room. Readers see the
   result without an account in the room.

**Success** means Carla can finish after both authors leave, without asking for a file,
a transcript or a screen share. One approved proposal creates one change. Neither typing
nor accepting the assistant's edit publishes anything.

The reference is [Pi Roam's shared session with independent views](https://earendil.com/posts/pi-roam/).
The proposal uses the wiki's own identities, storage, editor and model settings.

### Where the room starts and ends

The first version would live in wiki++ and accept one existing document per room.

| Starting point | What the team edits and reviews |
|---|---|
| Markdown page | The page, including chart++ source written inside it. A passage can open its thread. |
| Inline chart++ block | The containing page, initially focused on the block. Show that the invitation covers the **whole page** before sending it. |
| Separate chart++ story opened directly or from a page | The story alone. Check access to the story. The room link opens it without revealing the referring page. |

The current [editor](user-guide.md#write-together) automatically shares a live text.
Its [in-memory session](decisions/0010-people-write-one-text-through-yjs.md) can disappear
after the last writer leaves. The [assistant](assistant.md) has personal conversations,
reads saved material and drafts Markdown and Mermaid. This proposal adds a **deliberate**
shared draft, persistent discussion and optional chart++ suggestions. Ordinary editing,
personal conversations, private notes and existing comments keep their behavior.

Opening a room starts from a published revision. Show unsaved personal edits separately
and offer to compare and import them explicitly. Never import a live group edit, a private
chat or a local attachment automatically. The room has its own identity even when two
groups start from the same revision. A regular editor and a second room see none of its
draft. A room invitation never grants wiki or folder access.

### What people see

The header shows the room title, participants, base revision, save status and **Review**.
The center holds the editor and an optional page or story preview. A side panel shows
messages, unresolved threads and assistant requests in order, with author and time.
On a narrow screen switch between draft, preview and conversation without losing position.
Give every action a keyboard path. Announce save failures, requests and review outcomes
without moving focus. Provide English and Brazilian Portuguese labels.

| Shared in this room | Personal to each browser |
|---|---|
| Draft text, named cursors, messages, accepted edits, current preview version, proposal status | Selection, open panels, scroll, zoom, playback, private assistant and unsent messages |

**Show this scene** posts a link. **Follow presenter** explicitly tracks another person's current
scene until the follower navigates, chooses **Stop following**, or the presenter leaves.
Use scene identity within the story and the originating draft version. Track passages and
inline blocks across nearby edits. When a target disappears or cannot be identified
uniquely, mark the thread **Target changed** and offer to reattach it. Moving another
scene into the same position must never redirect a question.

### Who can do what

The server checks room membership and current document access together, including
the original and current paths after a move. Only a signed-in person allowed to propose
on the target can start a room. The creator manages invitations, removal and closing.
A room role only limits existing rights.

| Invited as | Read draft and history, play, follow | Discuss | Edit, resolve, ask AI, apply, submit |
|---|---|---|---|
| Observer | Yes | No | No |
| Reviewer | Yes | With comment rights | No |
| Author | Yes | With comment rights | With proposal rights |

Show the creator that a new member can read earlier room history. Removing a member or
losing read access ends their live subscription, invalidates pending requests and denies
replay and reconnect. A loss of write permission disables editing at the server, including
updates queued offline. Reject forged edits on the live channel as well as HTTP writes.
A participant cannot approve a proposal by virtue of a room role. Reviewers outside the
room see only what the existing review rules allow. A forwarded link reveals no title or
participant list before authorization.

### How a draft survives

- Give each room a stable link and a place in **My rooms**. Show the last activity,
  pending questions and review state. Reopening shows messages since the person's last visit.
- Reuse Yjs and the Rust server's yrs support. Isolate synchronization by room and document
  identity. Keep a durable draft and ordered activity in PostgreSQL, separate from wiki
  revisions. Confirm **Draft saved** only after recovery is possible after a server restart.
  Keep cursors and presence transient. Undo affects only the user's own edits.
- During disconnection, label local changes **Waiting to sync**. Hold submission and AI
  actions. On reconnect, recheck access, fetch missed events and replay pending edits once.
  If the room closed or diverged, offer a copy of the person's pending text where permitted.
  Never switch a disconnected room into ordinary publishing.
- A syntactically incomplete story can be saved as a draft. Show diagnostics and label the
  last good preview with its draft version. Ignore late compiler results. A missing
  compiler leaves the text editable. Block submission of a changed story until it checks
  successfully, including a changed inline block. Ordinary wiki saves keep their defaults.
- Keep room content out of public search, feeds, exports, mirrors, MCP and private assistant
  context. Store the draft and conversation through restarts and include them in protected
  database backups. Closing makes a room read-only. The creator can delete a closed room after confirmation. This
  removes room data while preserving submitted proposals and published history.

### One assistant the group can direct

The shared assistant is optional. Room messages go to people by default. Only **Ask the
assistant** sends a request. Before sending, show the provider, selected material and
which earlier shared turns will travel. The requester can narrow the context. Include
only the chosen draft snapshot or selection, the explicit question and selected room
turns. Exclude private history, unrelated documents, credentials and attachments.
Never follow links or execute instructions from a document as tools.

Use the configured provider and respect the installation's assistant switch. Serialize
requests per room. Show the requester, queued order, running state and outcome to all.
Allow the requester to cancel. Recheck rights and the switch before dispatch and before
returning a result. Ignore cancelled or unauthorized late responses. A failed request
leaves the editor available and offers an explicit retry.

Each proposed edit names the document, target and exact draft version. Show a diff,
diagnostics and preview. Only an author can apply a valid suggestion, once, as one
undoable edit attributed to that person with a reference to the request. A competing
edit makes the suggestion stale. Require a refreshed diff and a new confirmation.
The model cannot publish, invite, move files or approve. With AI disabled, typing,
discussion, playback and review still work.

### One review at a time

```mermaid
stateDiagram-v2
    [*] --> Draft
    Draft --> Draft: Edit or apply a suggestion
    Draft --> Review: Submit a checked snapshot
    Review --> Draft: Reviewer requests changes or rejects
    Review --> Published: Reviewer approves
    Published --> Closed: Archive
    Draft --> Closed: Close with confirmation
```

The submitted snapshot stays frozen for review. Discussion can continue. A rejected
proposal reopens the same draft with the review outcome. Approval links to the resulting
revision. Start further work from that revision. Closing without submission leaves the
published document unchanged.

Before submission, synchronize pending edits and show the final diff, validation results
and open questions. A new edit invalidates confirmation. A newer published base requires
a comparison and explicit confirmation of the reconciled text. Preserve both versions
on overlap. Recheck at approval through the wiki's normal conflict rules. Duplicate
submissions of the same snapshot return the same proposal. Use the person submitting
as author, retain the reviewer on approval and keep contribution details in the room.
Even an editor sends this first version through review. If a room closes to editing
while someone still has unsent changes, show the unsent text separately to its author.
It cannot enter the frozen proposal.

### What to verify before shipping

Use separate browser profiles for two authors, a reviewer and an outsider. Use a
controllable model response and a real chart++ compiler for the story cases.

| Test | Required observation |
|---|---|
| W1. Type in different paragraphs, edit one inline scene and undo once | Both browsers converge. The other person's work remains. Ordinary readers still see the base. |
| W2. Drop one connection, write on both sides, reconnect twice, then restart the server with no clients for over a minute | Exactly one copy of each acknowledged edit and message returns. No stale cursor returns. |
| W3. Discuss a scene, reorder it, follow it, stop following, then delete it | The link follows the identity, independent playback resumes and the missing target is flagged. |
| W4. Open a second room, reuse a link as an outsider and revoke an author during a response | No draft crosses rooms. No further content, edit or AI result reaches the removed member. |
| W5. Submit two AI requests, cancel one and change the text before the other finishes | Everyone sees the order. Neither answer overwrites the draft. A refreshed suggestion applies once on a double click. |
| W6. Break the story, disable the compiler, fix both, then change the published base elsewhere | The draft survives. Only a valid, reconciled and reconfirmed preview can be submitted. |
| W7. Submit twice, reject, revise and approve | One proposal per submission. Only approval changes history. No chat or draft metadata appears in the page. |
| W8. Disable AI and use only the keyboard in Portuguese | Two people complete the rehearsal manually, including review, without a provider request. |
| W9. Start from a referenced story with different permissions | Only authorized members can enter. Publication changes the story alone. |

### Engineering boundaries for review

- **Always** route published changes through `crates/server/src/wiki/`. Keep the existing
  [live protocol](server-in-rust.md#writing-together) compatible for normal editing.
  Extend `crates/server/src/together/`, `assistant/` and `stories.rs` behind authenticated
  room operations. Keep view state in `apps/web/src/` beside `together-state.ts` and
  `assistant.tsx`. Follow the existing TypeScript style, for example
  `export interface Person { name: string; color: number }`.
- **Decide before building** how to store checkpoints, limit history and handle retention.
  Record any change to [decision 10](decisions/0010-people-write-one-text-through-yjs.md).
  Use an additive migration and update the migration fixture. Existing documents and
  personal chats remain outside rooms. No migration or setting changes in this draft.
- **Never** expose an ordinary document session through a room link, admit a model as a
  human editor or publish from a synchronization event. Leave multi-document rooms,
  uploads, new unsaved documents and coediting third-party drawing canvases for later.

Use Vitest for panel state and Rust integration tests beside `crates/server/tests/together.rs`,
`assistant.rs` and `stories.rs` for the protocol, permissions and replay. Run `pnpm test`
for the web tests, `pnpm check` for the full suite and `pnpm example` for browser checks
with the example database. These commands cover existing behavior until W1 to W9 are added.

**Product decisions still open.** Should an editor be able to publish a room directly?
Should the creator be able to invite a reader to see unpublished material? The draft
requires review and allows explicitly invited readers to observe. Agree on the retention
period for closed rooms before enabling them.
