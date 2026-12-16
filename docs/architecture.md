# Architecture

```mermaid
flowchart LR
  person([Person]) --> web[apps/web<br/>React]
  agent([Agent]) -->|MCP, /mcp| server
  web -->|/api| server[apps/server<br/>Hono]
  server --> core[packages/core<br/>links, words, problems]
  server --> db[(PostgreSQL<br/>or PGlite)]
  server -->|build --html| lcl[lonely-chart<br/>command line]
  web -.->|isolated frame| story[A story, one HTML page]
  web -.->|frame, messages| drawio[draw.io, optional]
```

| Folder | What it holds |
|---|---|
| `packages/core` | What a document says, by kind: its title, words, links, tags and problems. It also checks paths and finds what a link names. It reads no file and no database |
| `apps/server/src/wiki.ts` | The one place that writes documents. The API and the agents both go through it |
| `apps/server/src/app.ts`, `mcp.ts` | The two doors: JSON for the screens, tools for agents |
| `apps/server/src/stories.ts` | Runs lonely-chart and caches the pages by their content |
| `apps/web/src/diagrams` | How each kind is drawn and edited |

## How a save works

1.  A **change** arrives: a message and one or more **edits**. Each edit names the revision its author read.
2.  `examine` looks at every edit against the wiki as it is now. A **problem** refuses the whole change: the content does not parse, the story does not compile, or the document changed since it was read. A **warning** only informs, such as a link to a page nobody wrote.
3.  A proposal stops there and waits. Publishing takes a lock, examines again inside the transaction, and adds one **revision** for each document.
4.  The links of those documents are read again, and then every link of the wiki finds its target again, since a new page can answer an old link.

Revisions are never changed or removed. The tables of links and words, and the built stories, are derived from them.

## What a link finds

In this order: a path beside the source, a path from the root, a path that a document had before it moved, then a file name or title that only one document has. When two documents share a name, the link finds neither, and **Upkeep** lists it. Case and accents do not matter.

## What the wiki does not trust

| What | What stops it |
|---|---|
| HTML in a page | Shown as text. The security policy of the screens also refuses inline scripts |
| A story, which runs its own script | An isolated frame with an origin of its own: no cookie, no access to the wiki |
| XML with entities, and compressed draw.io pages that grow without end | Refused before parsing; 16 MiB at most |
| A write from another site | The cookie is `SameSite=Strict`, and the API checks the origin |
| A page that gives orders to an agent | The agent is told that documents are information. What really limits it is its role: it proposes, and a person decides |

A frame in a column of text asks for the embedded player, with `&embed`: the stage over one line of controls. It came to lonely-chart on 2026-12-16. An older build ignores the word and shows the whole player, cut in a narrow frame.

Opening a page asks nothing of another server. The security policy blocks it, so an image at an outside address does not load.
