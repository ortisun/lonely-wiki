# Roadmap

## Built

Stories that play inside a page, in the embedded player of lonely-chart; pages and five kinds of diagram and image with versions, comparison and restoring; proposals and review; links, typed relations, links back, the graph and upkeep; search in Portuguese and English; access for people and agents; the tools for agents.

## Next, in this order

1.  **Export and import as a folder of files,** then a mirror in git. The paths are already valid file names and the content is already the file.
2.  **Stories that name other files.** A story is built alone today, so a view that reads a `.mmd` beside it is refused.
3.  **Search by meaning,** beside the search by words. It needs a decision: which model makes the vectors, and whether the text may leave the machine.
4.  **Merging** a proposal with a page that changed meanwhile, when they touch different lines.
5.  **Sign-in with an identity provider** (OpenID Connect), permissions by folder for reading, and comments. Today whoever has access reads everything.

## Known limits

*   After each publication every link is resolved again. That is simple and correct, and will need an index at some tens of thousands of documents.
*   Search shows documents that have all the words, not some of them.
*   An image is stored in the database, up to 8 MiB with its encoding.
