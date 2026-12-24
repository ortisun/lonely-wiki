# The layer for agents

The wiki serves the Model Context Protocol at `/mcp`. An agent signs each request with its own token, so the history shows which agent wrote what.

## What an agent may do

| Role | Tools |
|---|---|
| reader | `search`, `list_documents`, `read_document`, `neighbors`, `history`, `read_revision`, `upkeep` |
| proposer | Those, and `writing_guide`, `check`, `propose_change`, `get_change`, `comment` |

An agent cannot be an editor: no agent approves a proposal, its own or another's. A proposer may also have **folders where it publishes without a review**, such as `drafts` or `meetings`. A change that touches one path outside them is refused whole.

An agent reads what a person with its access would read: the owner can close a folder to it in **Access**. What is closed does not appear in any answer.

## Comments

An agent is under the rules of **Access** as a person is: a folder or a page closed to it is in no answer, and where only some change, its change is a proposal even in a folder where it publishes alone. The description of `propose_change` names those folders. An agent does not enter the session in which people write a text together: its change is a version from outside it, which the people in the session are told of and which the next save joins.

`read_document` brings the open comments of a document, and `upkeep` lists the open ones of the wiki, with the pages whose day of review passed (`review`) and what nobody changed in a year (`old`). A page names that day in its front matter, as `review: 2027-03-01`, and an agent that read a page again proposes the next day there. With `comment` an agent asks, or answers one. With `quote`, the exact words of a page as a reader sees them, the comment is about those words and the page shows them marked; words that are not in the page are refused. `@` and the name of a person tells that person. A comment is not in the history and changes no page, so it needs no review. An agent resolves only the conversations it started.

## How one change goes

1.  `search` for the subject, so the agent extends a page instead of writing a second one.
2.  `read_document` for each page it will change. The answer has the revision, who created the document and who changed it last.
3.  `writing_guide` gives the format of a kind and a small valid example.
4.  `check` says what would be refused. For a story of lonely-chart that is the compiler, with the line of each error, so the agent corrects it alone.
5.  `propose_change` with the pages and diagrams that belong together.
6.  A person opens **Review**, sees the changed lines and both drawings, and approves or rejects with a note. `get_change` gives the agent the note.

When a page changes while a proposal waits, the two are joined if they touch different lines, and the review shows the result as it would be published. When they touch the same lines, or the document is a drawing, the proposal can no longer be published, and the review says so. The agent reads the page again and proposes again. `propose_change` lists in `merged` the paths that were joined at once.

**Access** shows the last 100 calls: the agent, the tool, the start of what it asked, and whether it was refused. Revoking an access takes effect on the next request.
