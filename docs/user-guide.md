# User guide

wiki++ keeps pages, diagrams and files in one versioned, linked collection. People read the same documents, but what they may see or change depends on their role and the rules for each folder. Every published edit has an author, a message and a revision that can be inspected later.

This guide follows a normal day in the wiki: find something, read it, improve it, publish or propose the change, and keep personal notes around the shared knowledge.

## Find your way around

The sidebar has four main areas:

* **Search** finds documents you may read. Press `Ctrl+K` on Windows and Linux or `Command+K` on macOS to focus it. On a phone the same shortcut opens the menu first.
* **Favorites** holds documents you marked with a star. The first five appear in title order; expand the list to see the rest.
* **Documents** is the folder tree. **New** starts a page, diagram, image or file.
* **Shortcuts** opens recent changes, proposals waiting in **Review**, notices, **Study**, **Notebook** and the graph. Owners may add links of their own.

The account, theme and sign-out controls are at the bottom. On a narrow screen, choose **Menu** to open the sidebar.

### Search

Search matches titles, paths and indexed document content without showing content you cannot read. Results include pages and diagrams. Text and CSV attachments are searchable too. Titles are favored when the words match.

Useful searches include:

```text
settlement retry
tag:operations
tag:payments timeout
```

If semantic search is configured, **Close in meaning** can suggest documents that do not contain the exact words. The installation sends the query and indexed document text to its configured embedding service; ask the owner which service is in use.

Open **Graph** to explore links visually. Search within the graph, select a document to inspect its connections, and open the document from its label. The graph follows the same access rules as search.

[![Graph of the card payments example with blue page nodes and green diagram nodes.](assets/tour/graph.jpg)](assets/tour/graph.jpg)

In the card payments example, circles represent pages and green squares represent diagrams. [Inspect one page’s connections](visual-tour.md#explore-a-relationship).

### Favorites

Open a document and choose the outlined star. It becomes solid and the document appears under **Favorites**. Choose it again to remove the favorite. Favorites are personal: other people cannot see them, and visitors and agents do not have them.

A deleted document or one you can no longer read disappears from the list. Its mark is retained, so it returns if the document is restored or access is reopened.

## Read a document

The document header shows its kind, creator, last editor and access restrictions. The right margin, or the area below the text on a small screen, shows outgoing links, backlinks, headings, tags and history.

Common actions are:

* **Edit** opens the document editor.
* **Present** starts slides for a page or shows a diagram or image for presentation.
* **History** compares and restores revisions.
* **Graph** opens the connections around this document.
* **Follow** adds future changes and comments to **Notices** and, when configured, email.
* The star adds or removes a favorite.
* **More actions** contains study, review scheduling, move, print and delete when they apply.

While reading, press `E` to expand the document and hide both side areas. Press Escape to restore the layout. Press `F` to use browser full screen and `P` to present. These reading shortcuts do nothing while focus is in a text field, editor, menu or dialog.

[![Authorization page with a reading estimate, a process diagram and links to the issuer and clearing pages.](assets/tour/reading.jpg)](assets/tour/reading.jpg)

### Highlights, comments and the notebook

Select words in a page to see **Highlight**, **Add a note** and **Comment**.

* A highlight and its note are private to you.
* A comment is visible to everyone who can read the page. Type `@` to mention a person.
* When enough people independently highlight the same passage, readers see that the passage is popular and how many people highlighted it, never who.

Open **Shortcuts → Notebook** to find all your highlights and private notes. You can filter them, return to their passages, remove and undo a highlight, or export the current view as Markdown. The export is made in your browser.

## Create a document

Choose **New** beside **Documents**, then choose a kind:

* **Page** for Markdown knowledge.
* **Mermaid**, **Excalidraw**, **draw.io**, **BPMN** or a chart++ story for a diagram.
* **Image** for PNG, JPEG, WebP or GIF.
* **File** for PDF, Office, OpenDocument, CSV, plain text or ZIP.

Enter the name with its folder, such as `payments/Authorization`. The screen adds the extension for the chosen kind. If documents of that kind exist under `templates/`, **Start from** offers them as templates.

A page can combine prose and diagrams. Paste or drop an image or attachment into the editor to save it with the page. **Insert a diagram** creates an embedded diagram; **Make it a document** turns one into a separate linked document when it needs to be reused.

### Write a page

The visual editor shows headings, lists, tasks, tables, formulas and pictures as you work. Switch to **Markdown** to edit the saved source directly. Both modes edit the same content.

A useful page might begin like this:

````markdown
---
tags: [payments, operations]
---
# Authorization

Authorization reserves an amount before [[Capture]].

## Failure path

See [[Retries|the retry policy]] when the issuer does not answer.

```mermaid
sequenceDiagram
  Merchant->>Issuer: authorize
  Issuer-->>Merchant: approved
```
````

`[[Capture]]` is a wiki link. `[[Retries|the retry policy]]` has a different visible label. Links to missing pages remain useful: they show what needs to be written, and **Administration → Upkeep** lists unresolved links.

The visual editor provides familiar keyboard shortcuts on macOS and other systems:

| Format | macOS | Windows and Linux |
| --- | --- | --- |
| Bold | `Command+B` | `Ctrl+B` |
| Italic | `Command+I` | `Ctrl+I` |
| Link | `Command+K` | `Ctrl+K` |
| Inline code | `Command+E` | `Ctrl+E` |
| Heading 1, 2 or 3 | `Command+Option+1/2/3` | `Ctrl+Alt+1/2/3` |
| Bulleted list | `Command+Shift+8` | `Ctrl+Shift+8` |
| Numbered list | `Command+Shift+7` | `Ctrl+Shift+7` |
| Task list | `Command+Shift+9` | `Ctrl+Shift+9` |

[![The visual editor shows the Authorization text, embedded diagrams and suggested links.](assets/tour/edit.jpg)](assets/tour/edit.jpg)

In **Visual**, the embedded diagrams appear in the text. The suggestions panel offers related material to link or embed.

### Write together

Open the same page or chart++ story to [work together](shared-authoring.md).
Use **Copy link** on the page to read together or in **Edit** to write together.
Select a name to follow that person’s pointer. **Live pointers** disconnects
pointer sharing and removes you from the list of readers. The browser remembers
this choice. Editors still see who writes with them.

When two people edit the same page, each sees the other's text and cursor as it is typed. A save is still one versioned change. If changes cannot be combined safely, the editor shows the conflict and preserves your text so you can compare it with the current revision.

The browser keeps a local draft when possible. Leaving with unsaved work asks for confirmation. A local draft is a recovery aid, not a published revision or a backup.

## Publish or propose

Before saving, describe what changed and why. A clear message such as `Explain the retry limit` is more useful in history than `Update page`.

* Choose **Publish** when your role and the document's rules let you make the change live immediately.
* Choose **Propose** to send the change for review. A proposer sees this instead of Publish. An editor may also propose deliberately.

Open **Shortcuts → Review** to inspect pending proposals. A reviewer can compare the changes and approve or reject them. A folder may be readable by everyone while only a named group can publish there; other authors propose changes to that folder even if they normally publish elsewhere. See [Sign-in and access](sign-in.md#who-reads-and-who-changes-a-folder-or-a-page).

### History and restoration

Choose **History** on a document. Select a before and after revision to compare them. A published revision records its message, author, time and, when applicable, approver.

Choose **Restore** on an earlier written revision to make it current. Restoration creates a new revision and preserves everything that happened between the two versions. Deleted documents keep their history and can be restored by someone with permission.

### Move a document

Drag a document from **Favorites** or **Documents** onto a folder, or choose **Move** from its row or **More actions**. Review the destination and every internal reference that needs to change before confirming. If any affected document requires approval, the complete move is proposed for review instead of partially published.

[![Move preview from concepts to payments with a warning about Fraud score and seven documents needing link updates.](assets/tour/review.jpg)](assets/tour/review.jpg)

The preview lists seven affected documents. Expand a row to compare the proposed links, or choose **Cancel** to leave them unchanged.

## Present pages and diagrams

Choose **Present** or press `P` while reading a saved page, image or diagram.

[![Opening slide with the Authorization heading and a short explanation of the hold.](assets/tour/present.jpg)](assets/tour/present.jpg)

For a page, its title and introduction form the opening. A level-one or level-two heading starts a slide, and a horizontal rule can split a section. Long sections continue on additional slides at natural block boundaries. Tables, code blocks, formulas, embedded diagrams and other large objects are kept whole and may scroll inside the slide.

| Action | Keyboard |
| --- | --- |
| Next slide | Right, Down, Space or Page Down |
| Previous slide | Left, Up or Page Up |
| First slide | Home |
| Last slide | End |
| Open or close the overview | `O` or Escape |
| Enter or leave full screen | `F` |
| Close the presentation | Escape |

Swipe left or right on a touch screen. A swipe is ignored when selecting text, using an interactive object or scrolling wide content. Links to headings and footnotes jump to the slide that contains their target.

## Keep personal knowledge

wiki++ has three different personal tools. They do not turn into shared documents unless you deliberately publish material separately.

### Personal notes

Choose **My notes** above Favorites, then **New note**. Add a title, optional topic and text. Pin important notes, search their title, author, topic or text, and save with **Save note**, `Ctrl+S` or `Command+S`.

Every new note is private. Its author may share it with selected people or make it readable by everyone who can read the wiki. Only the author can edit it or change its audience, and agents cannot read personal notes. Personal notes do not enter document search, the graph, feeds, Git mirrors, chat or MCP. Read [Personal notes](personal-notes.md) for the complete privacy model.

### Study notes and spaced repetition

Open **Shortcuts → Study**, choose **New study note** from a document's actions, or select a passage and choose **Study**. A study note is private to your account and can link to other study notes and back to a source document.

Add a question to turn the note into a review card. In a review session:

* Press Space to reveal the answer.
* After revealing, press `1` for Again, `2` for Hard, `3` for Good or `4` for Easy.

The server saves each grade immediately and chooses the next interval. Changing the question or answer restarts the card. The [study guide](study.md) explains note types, links, visibility and the full schedule.

### Page review dates

Page review dates are different from study cards. Choose **Schedule review** in a page's actions to set the day by which someone should check that the shared page is still true. When the day passes, the page warns readers and **Administration → Upkeep** lists it. Saving the date is a normal published change or proposal.

## Use the AI assistant

When the installation has enabled a model, signed-in authors who can propose changes see **AI assistant**. It can answer from the current page or the whole wiki, draft a page, edit a page, draw Mermaid or plan a reorganization.

1. Choose the context and model before the first message.
2. Ask a question or describe the change. Enter sends; Shift+Enter adds a line.
3. For a draft, open the preview and check facts, paths, links and warnings.
4. Edit or remove draft items if necessary, then check again.
5. Choose **Send for review**. The result is a proposal, never a silent publication.

The provider receives your prompt, recent conversation context and the bounded wiki material selected for the request. Unsaved text, comments and attachments are not included. Conversations are private to their author, but a configured cloud provider may have its own retention policy. Read [The AI assistant](assistant.md) before using it with sensitive content.

## Diagrams and files

Diagrams are versioned documents and can link to pages. The editor depends on the format:

* Mermaid and chart++ stories are text.
* Excalidraw, draw.io and BPMN use visual editors.
* A diagram embedded in a page opens over that page for editing.

[![A Mermaid state diagram branches into authorization and decline, then clearing, reversal or settlement.](assets/tour/diagram.jpg)](assets/tour/diagram.jpg)

An image or attachment has its own path and revision history. The wiki serves active attachments only to readers who may see them. Printing a document uses the browser's print dialog; choose **Save as PDF** there when needed.

### Edit a chart++ story

Open a story and choose **Edit**, or choose **Edit this diagram** on a story inside a page. To start in a page, place the cursor on an empty line and choose **Insert chart++ example**. This writes a complete, editable story about a handoff from Salesforce to Jira.

1. Choose **Motion effects**. **Edit line** shows the current `reveal` or `hide` action, or the first available one. Check the target.
2. Choose a family, an effect and a timing curve. Try **Travel → Rise** and `sine-out`. **Replay effect** shows the motion before the change. **Apply effect** updates the source. A hide plays the entrance backwards. Choose **Fade only** to remove the transform. The preview respects reduced motion.
3. Choose **Shapes and logos** and check the appearance under **Edit line**. Browse a set or search all 13,044 entries. Try `Salesforce`, `Jira`, `BPMN` or `gateway`. Select a drawing to apply it. The editor adds its import if needed. Product marks belong to their respective owners.
4. Play the story in the preview. Undo in the text editor if needed. Finish the diagram and publish the page or send it for review as usual.

On a phone, **Apply effect** spans the width below the preview. Use the arrows below the asset search to browse results.

The pickers work on single-line YAML actions and appearances, including the example above, and self-closing XML elements on their own lines. For other layouts, edit the source directly. Complex imports or styling may require manual adjustment. The player accepts the full chart++ syntax. A concurrent edit invalidates an open selection, so reopen the picker before applying. Existing stories, permissions, review requirements and database records stay unchanged.

Compare all 60 presets in the [animated gallery](https://ortisun.github.io/chart-pp/guide/motion-gallery/) or see the [wiki toolbar](visual-tour.md#animate-a-handoff). If the server reports an unknown motion or set, ask the operator to [upgrade the chart++ executable](online.md#chart-compatibility).

## Notices, recent changes and upkeep

Choose **Follow** on a document to receive notices about changes and comments. You can also follow a folder or the whole wiki from the notices screen. Email is optional; in-wiki notices work without it.

**Recent changes** shows what was published. **Administration → Upkeep** helps maintainers find unresolved links, unlinked documents, overdue page reviews, old pages, open comments and service failures. Reading counts record how many times a document was opened, never who opened it.

## Access and privacy

Roles establish the broad permission level:

| Role | What it normally does |
| --- | --- |
| Reader | Reads documents available to the account |
| Proposer | Reads and submits proposals |
| Editor | Publishes and reviews proposals |
| Owner | Manages the installation, access and all content |

Owners can create groups, close a page or folder to selected readers, or let everyone read while only selected people publish. A closed document is absent from the tree, search, graph, history and notices for someone outside the rule.

If anonymous reading is enabled, visitors can read published, open documents, public notes, search and the graph. They cannot see history, comments, proposals or closed folders, and cannot change anything. Personal notes, study notes, highlights, assistant conversations and favorites remain account-specific.

For account recovery, second factors, identity providers, [Hodor](https://ortisun.github.io/hodor/), SAML, LDAP and detailed access rules, see [Sign-in and access](sign-in.md).

## Keyboard reference

| Context | Shortcut |
| --- | --- |
| Focus wiki search | `Ctrl+K` or `Command+K` |
| Expand reading | `E` |
| Browser full screen while reading | `F` |
| Start presentation | `P` |
| Restore reading layout | Escape |
| Save a personal note | `Ctrl+S` or `Command+S` |
| Send an assistant message | Enter |
| Add a line in an assistant message | Shift+Enter |
| Reveal a study answer | Space |
| Grade a revealed study card | `1`, `2`, `3` or `4` |
| Save a comment or highlight note | `Ctrl+Enter` or `Command+Enter` |

Presentation navigation has its own complete table in [Present pages and diagrams](#present-pages-and-diagrams).
