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

A wiki whose owner chose a logo shows it where the mark stands, at the height of the mark, in the sidebar and on the sign-in page ([the name, the logo and the menu](#the-name-the-logo-and-the-menu)). The two shapes stay everywhere a kind is shown.

## Icons

The icons are drawn for the wiki on a grid of 16, with square ends, as the mark. An icon stands beside its words. A button with an icon alone has its name in `aria-label` and in `title`.

## Two languages

The screens speak English and Brazilian Portuguese. The first time, the wiki takes the first language that the browser asks for: Portuguese when it is `pt`, such as `pt-BR`, and English for any other. A person changes it with the switch "English / Português", in **Your account** and under the form of the sign-in page. Each language carries its own name there, so whoever reads only one of them finds it. The browser keeps the choice, and the page loads again in the other language.

The code is `apps/web/src/words.ts`, and the Portuguese is `apps/web/src/words.pt.ts`. The rules, for whoever changes a screen:

*   **The English sentence is the key.** A screen writes `t("Recent changes")`, and the dictionary holds `"Recent changes": "Mudanças recentes"`. No sentence gets an invented name, so the source reads as the screen does, and a sentence without an entry still shows in English.
*   **Every sentence of the screens goes through `t`, `plural` or `rich`.** That is the text, an `aria-label`, a `title`, a `placeholder`, an `alt`, the title of the window, an error or an empty state that the screens write, and the message of a change that the screens write for the person, such as "Move a.md to b.md". A value takes the place of a name between braces: `t("Loading {path}…", { path })`.
*   **A sentence with an element inside is one entry.** Portuguese does not order its words as English does, so a sentence is never joined from pieces. `rich` puts an element where a name is, and gives the words between two tags to a function:

    ```tsx
    rich("Nothing is at {path}.", { path: <code>{path}</code> })
    rich("The wiki is empty. <link>Write the first page</link>.", { link: (words) => <a href="/new">{words}</a> })
    ```

*   **A sentence that counts uses `plural`,** with one entry for each form: `plural(count, "{count} document", "{count} documents")`. The language decides which numbers are one. In Portuguese zero is, so the screens say "0 documento".
*   **One English word with two meanings gets a note after a bar.** "Change" is a noun above a column, "Mudança", and a verb on a button, "Trocar". The button writes `t("Change|verb")`, and the note is never shown.
*   **A name that the server or the core gives in English is translated where it is shown:** the kinds of document, the relations that the wiki finds by itself and the roles, all in `kind-names.ts`.
*   **Dates and numbers take `locale`,** which is `pt-BR` or `en-US`.
*   **One word for one thing.** The words of the table below are used everywhere, and a sentence that needs another word adds it to the table.

| English | Portuguese | English | Portuguese |
|---|---|---|---|
| change | mudança | page | página |
| revision | revisão | diagram | diagrama |
| proposal | proposta | story | história |
| Review | Para revisar | folder | pasta |
| Publish | Publicar | path | caminho |
| Propose | Propor | kind | tipo |
| Discard | Descartar | link | link |
| Delete | Excluir | Links to | Aponta para |
| Move | Mover | Linked from | Apontado por |
| Upkeep | Manutenção | Embeds | Embute |
| Search | Buscar | comment | comentário |
| Sign in, Sign out | Entrar, Sair | owner, editor | dono, editor |
| Access | Acesso | proposer, reader | proponente, leitor |
| Graph | Grafo | visitor, agent | visitante, agente |
| Settings | Configurações | Favorite | Favorito |
| logo, menu | logo, menu | template | modelo |

What is not translated: the content of a document, the name that the owner gives the wiki and the labels of its menu, the names of products and formats, the blank document that a new one starts from, and what the server says (see the known limits in [the roadmap](roadmap.md)). Excalidraw and draw.io are told the language and speak it. The palette of BPMN, the search of the text editor and the player of lonely-chart speak English.

`apps/web/test/words.test.ts` reads the source of the screens and refuses a sentence without its Portuguese, an entry that no screen says, and an entry whose names between braces or tags differ from those of its key. It finds a sentence by its place, so the first argument of `t` and `rich`, and the two forms of `plural`, are written there between double quotes, never as a variable.

A third language enters in three places: its code in the type `Language` and its row in the table `LANGUAGES` of `words.ts`, with its own name, its locale and its dictionary; a file `words.<code>.ts` with the same keys as `words.pt.ts`; and that dictionary in the test, which then holds it to the same rules. The switch shows every language of the table. A language that counts in more than two forms, such as Russian, needs `plural` to take one sentence for each form first.

## The sidebar

It is on every screen, in this order:

1.  **The mark and the name.** The logo and the name that the owner chose, or the mark and "lonely-wiki". It leads to the first page.
2.  **The search.**
3.  **Where things happen:** recent changes, review, notices and the graph.
4.  **The menu of the owner.** The links written in **Settings**, without a heading, since their labels are the owner's words. A link to a document carries the shape of its kind, and one to an outside address the icon of a way out.
5.  **Favorites.** The documents that the person marked, in the order of their titles. The group is not there while the person has none, since an empty heading would say nothing.
6.  **The documents,** as a tree of folders.
7.  **Manage:** upkeep, import and export, and for the owner access and settings.
8.  **Who is signed in,** the theme and the way out.

What belongs to the wiki comes before what belongs to the product: the owner's links and the person's favorites stand above the tree, because they are the few places that someone chose, and the tree is everything.

*   The current place has a tint, a heavier name and the accent on its icon, so it does not depend on color alone. A document that is in the menu, in the favorites and in the tree is marked in the three.
*   The menu, the favorites and the documents scroll as one, between what is above and below them, so a long list of favorites does not push the documents out of the window.
*   On a phone the sidebar opens from the Menu button at the thumb, the whole of it scrolls as one page, and Escape closes it.

## The name, the logo and the menu

**Settings**, under **Manage**, is for the owner alone. It holds what makes the wiki belong to its people, and saves all of it with one button.

*   **The name** replaces "lonely-wiki" in the sidebar, on the sign-in page and in the title of the tab, and has at most 60 characters. Without one the wiki is called lonely-wiki.
*   **The logo** is an image that is a document of the wiki (`.png`, `.jpg`, `.jpeg`, `.gif` or `.webp`), chosen in a list of them, so it has versions as any document has. A line under the list shows the name and the logo as the sidebar will.
*   **Both are public, and the screen says so beside them.** The sign-in page shows them to someone who is not signed in, even in a wiki that is not public. So an image in a closed folder cannot be chosen: the list names it with "(in a closed folder)" and does not let it be picked. When the folder of the logo is closed afterwards, or the image is deleted, the wiki shows its mark again, and **Settings** says why and what to do.
*   **The menu** is a list of at most 12 links, so that the sidebar stays a sidebar. Each has a label of at most 40 characters and goes to a document of the wiki or to an outside address that starts with `https://`. One field takes both: a path of the wiki has no colon, so the two cannot be confused, and the field suggests the documents while the owner types.
*   **The order is changed with two buttons, Move up and Move down,** and a link leaves with Remove. They are buttons and not something to drag, so the keyboard and a phone do the same as a mouse. The focus follows the link that moved, a screen reader is told its new place, and at an end of the list the button that still works takes the focus.
*   **A link to a document that a reader does not read is not shown to that reader:** one in a closed folder, to whoever is not named there and to a visitor. The link is kept by the document and not by its path, so it follows a document that moves. When the document is deleted nobody sees the link, and **Settings** says so on its line.
*   **An outside link opens in a new tab,** says so to a screen reader, and tells the other site nothing about the page it came from.
*   What the server refuses is said under the button with the number and the label of the link, such as "Link 4, Old: an outside address starts with `https://`."

## Favorites

*   **Favorite**, among the actions of a document, is a star. It is an outline until the person marks the document and solid after, and the button is pressed for a screen reader, so the state is a shape and not a color.
*   The sidebar lists the favorites of the person before the documents, in the order of their titles. The list answers the button at once.
*   A deleted document, and one in a folder that was closed to the person, drop out of the list. The mark is kept, so the document comes back to the list if it is restored or the folder opens.
*   Favorites belong to one person. Nobody sees those of another, and a visitor and an agent have none.

## Templates

A template is a document kept in the folder `templates/` at the top of the wiki: a page, or a diagram of any kind. It is an ordinary document, with versions, a history and a place in the search, and whoever may write improves it as any other.

*   **New document** offers **Start from** when the wiki has a template of the chosen kind: the blank document, then each template by the name of its file. The new document starts with the content of the template. When no template is of that kind, the choice is not shown, so the screen is the same as before for a wiki without templates.
*   **Three names are replaced, and nothing else:** `{{title}}` becomes the name of the new document, `{{date}}` today as `2026-12-23`, where the person is, and `{{author}}` the name of whoever creates it. Anything else between braces stays as it is written.
*   A template is checked as every document of its kind, so it is a valid diagram with the three names still in it. That is true when a name stands where the format takes any text: between double quotes in a story or a sketch, in an attribute of a draw.io or BPMN diagram, and in a quoted label of Mermaid, `start["{{title}}"]`, since Mermaid reads a bare brace as a shape.
*   In a diagram, a name is written as the format asks, so a name with `&` or a quote leaves the diagram whole.
*   A template in a closed folder is offered only to who reads the folder.
*   A page template is better without a title of its own: a page without one is called by the name of its file, and `{{title}}` as a title would show in the list of documents as it is written. The same happens to a diagram whose format carries a name, such as a BPMN process named `{{title}}`: the list shows the template under that text, while **Start from** always shows the name of the file.
*   **Upkeep** does not list a template among the documents that nothing links to: a template is copied, not read.
*   An image and a file have no template: they come from the machine of the person.

## A document

Above the title, the folders and the file. Under it, the kind, who created the document and who edited it last. Then the actions, the first of them Edit, with **Follow** and **Favorite** among them. The connections, the headings and the history (who created it, who edited it last, the last change and the number of revisions) are at the right, and go below the text when the screen is narrow.

## Following and notices

A person chooses what they are told about, and reads it in one place.

*   **Follow**, among the actions of a document, turns into **Following**. Pressing it again stops. When the person follows the folder of the document, or the whole wiki, the button says **Following** and leads to **Notices**, where that is changed: stopping there would be a surprise on the page of one document.
*   **Notices**, in the sidebar, carries the number that was not read. Each notice is a sentence with who did what to which document, the message of the change or the words of the comment, the day, and a link to the change. One that was not read has a mark at its side, heavier words, and the words "Not read" for a screen reader, so it does not depend on color.
*   **Mark as read** is on each notice, and **Mark all as read** above the list. Opening the screen marks nothing: a person who only glanced still has the count.
*   **What you follow** lists the folders and the documents, each with **Stop following**, and takes a folder by its name or the whole wiki.
*   **By email** says where the message goes and lets the person turn it off. Without a server of email, or without an email on the access, the screen says so and what to do.
*   Nobody is told about what they did themselves, about a folder they do not read, or twice about one change.

## Code, formulas, notes and tasks

Code in a page is colored with four colors and no more: the words of the language, the texts, the numbers and the names being defined. A comment is in the muted color and slanted. Each color reads on the ground of a block of code in both themes, with a contrast of at least 4.5 to 1. A formula keeps the letters of KaTeX, which every reader of mathematics knows, a little larger than the text around it, and a wide one scrolls inside its own line. A note at the foot is smaller and muted, under a divider. A task is an item without its bullet, with a box in its place.

## Editing a diagram where it is read

A diagram is a document of its own, with its versions, and a page embeds it with `![[path]]`. Its editor still opens over the page, so nobody leaves what they were reading or writing.

*   **Edit**, in the line under a figure and on the page of a diagram, opens the editor of its kind in a dialog: the canvas of Excalidraw, draw.io or BPMN, or the text of a story beside the story as it plays.
*   **Publish** or **Propose** saves a version of the diagram and closes the dialog, and the page draws the new version. When the change waits for a review, a note says so with a link to it, since the page still shows the version of before.
*   **Insert a diagram**, in the editor of a page, asks for the kind and a name. The diagram is saved in the folder of the page, and its embed goes where the cursor is, on lines of its own. A cursor that never left the start, or that is inside the properties at the top, puts the embed after them or at the end of the page.
*   Escape closes the dialog only when nothing would be lost and the key was not pressed inside the drawing, where it belongs to the tool. A drawing that was not saved stays as a draft in the browser.
*   While the dialog is open, the page under it answers nothing, and the focus returns to the button that opened it.

An image or another file is chosen from the machine, so it keeps its own screen.

## Files in a page

A page carries pictures and attachments. Each one is a document of the wiki, with its path, its versions and its page, and the text embeds it with `![[path]]`, as it embeds a diagram.

*   **Three ways in, one result.** In the editor of a page, **Attach a file** chooses files from the machine, a picture in the clipboard is pasted in the text, and a file is dropped on the text. The embed goes where the cursor is, or where the file fell, on lines of its own.
*   **Saved with the page.** The files wait in the browser until **Publish** or **Propose**, and go in the same change as the page. A proposal therefore carries the page and its files together, and a reviewer decides them as one. A file whose embed was erased from the text is not saved.
*   **The preview shows what waits.** A picture is drawn and a file gets its card before anything is saved.
*   **Where it goes.** Beside the page, under its own name. A picture from the clipboard has no name of its own, so it takes the name of the page and the moment, `Clearing 2026-12-23 205248.png`. A name already taken gets a number.
*   **A file is not opened by the wiki.** It is shown as a card: the name, what it is, its size, and **Download**. The browser saves it and the tool of the person opens it. An image is drawn.
*   **What is refused is said at once**, above the text: a kind the wiki does not keep, with the list of those it keeps, and a file larger than 6 MiB, with its size.
*   A draft left in the browser keeps the text and not the files that waited. Attach them again.

## A Mermaid diagram

A Mermaid diagram keeps the look of Mermaid, as a sketch of Excalidraw keeps its own: its default theme on the light ground and its dark theme on the dark one, changed with the switch of the wiki. Its author can name another theme in the diagram. It sits in the same frame as every figure, in the middle, laid out for the width it has. Its letters are Mermaid's, since Mermaid measures them to size the shapes. No rule of the wiki reaches inside the drawing: the rules of the graph name the stage of the graph, because both call their shapes `node` and `edge`.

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
