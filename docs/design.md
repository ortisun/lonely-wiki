# How the wiki looks

The rules behind the screens, for whoever changes one. The values are in `apps/web/src/styles.css`, and the icons in `apps/web/src/icons.tsx`.

## What the look is for

People come to read. The page is the lightest surface, the text has the most room, and what surrounds it is quieter than it: the list of documents at the left on a tinted ground, and what is known about the document at the right in small type.

## Colors

The colors are the tokens of the light and dark themes of lonely-chart, so a story and the page around it are one surface. Both themes exist, and the person chooses.

| Token | Used for |
|---|---|
| `--page` | The reading surface |
| `--side` | The sidebar, the stage of the graph, a form, a block of code |
| `--line`, `--divider` | The edge of a button or a figure, and the rule between two rows |
| `--border` | The edge of a field, which needs a contrast of 3 to 1 |
| `--accent` | The main action of a screen, a link, and the current place in the sidebar. Nothing else |
| `--diagram` | The square of a diagram, in the list and in the graph |

A shadow means that something floats over the page. Only a dialog, the card of the graph and the menu button of a phone have one.

## Type

IBM Plex Sans for the screens and the text, and IBM Plex Mono for code. Both come from the build, as the rule that nothing loads from another server asks, and both are under the SIL Open Font License 1.1. Plex was drawn for technical documents, has the weights that a page needs, and looks the same on every system, which the fonts of each system do not.

A page of text is 16.5 pixels with lines of 1.7. The controls are 14 pixels. A small label above a list, such as "Documents", is 12 pixels and heavier, never in capitals.

## The mark, and the two shapes

The mark of the wiki is a circle and a square joined by a line: a page and a diagram, linked. The same two shapes are everywhere a kind is shown. A circle is a page and a square is a diagram, in the list of documents, in the line under a title and in the graph.

## Icons

The icons are drawn for the wiki on a grid of 16, with square ends, as the mark. An icon stands beside its words. A button with an icon alone has its name in `aria-label` and in `title`.

## The sidebar

It is on every screen, in this order: the mark, the search, where things happen (recent changes, review, graph), the documents, what the owner and the editors manage, and who is signed in. The current place has a tint, a heavier name and the accent on its icon, so it does not depend on color alone. On a phone it opens from the Menu button at the thumb, and Escape closes it.

## A document

Above the title, the folders and the file. Under it, the kind, who created the document and who edited it last. Then the actions, the first of them Edit. The connections, the headings and the history (who created it, who edited it last, the last change and the number of revisions) are at the right, and go below the text when the screen is narrow.

## The graph

*   The stage is tinted, and the legend, the zoom and the card float over it.
*   A page is a circle and a diagram is a square. The size grows with the number of connections.
*   A plain link is a thin line, an embed is dotted, and a relation with a name is darker.
*   A line stops short of each shape. Under the pointer or the focus, the lines of a document turn dark and get arrows that show the direction, a named relation shows its name, and the rest fades.
*   A card names the document under the pointer: its kind, its path, and how many documents it links to and is linked from.
*   The documents that nothing links wait in a row below the others.
*   Past 60 documents only the 24 most linked keep their name, until the picture is near or the pointer is on one.
*   The buttons at the right zoom and show the whole graph again. The wheel zooms and dragging moves, as before.

The only motion is the fading of the graph, of 120 milliseconds, and it stops when the system asks for less motion.
