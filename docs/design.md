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

A shadow means that something floats over the page. Dialogs, popovers, the graph card and the floating menu button use the same shadow.

## Forms and choices

*   **New document** shows an illustrated radio button for each kind. The extension follows the name. Use the arrow keys to change the kind or select a format or template. In Settings, the link destination suggests titles and paths as you type and accepts an outside address.
*   **More actions** opens a keyboard menu. Escape returns to the button. **Schedule review** opens the calendar on a page. Type the date in the order of the language of the screen, choose a shortcut or move among days with the arrows. A past date cannot be saved. Saving or proposing the date follows the same rules as editing the page.
*   **Files and folders** can be chosen with a button or dropped on the upload area. When the browser cannot read a dropped directory, use the folder button. The file editor previews a replacement before saving. Removing a replacement restores the published file. Import shows the plan first.
*   **Validation** is in `validation.tsx`. Put controlled fields in `Form` and use `Field` or `useIssue` for a compound control. A field shows a message after leaving an incorrect entry or attempting to submit. The first invalid field receives focus. Errors from the server keep their details in a separate notice.
*   **Leaving** by a link inside the wiki with unsaved work opens a dialog. Closing or reloading the tab is handled by the browser.

The shared controls use React Aria Components, the wiki icons and the tokens in `controls.css`. A popover inside a modal stays inside that dialog. Both themes have visible focus, selected and disabled states. Motion follows the reduced motion setting.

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
| second factor | segundo fator | recovery code | código de recuperação |
| authenticator app | aplicativo autenticador | phone | celular |
| Settings | Configurações | Favorite | Favorito |
| logo, menu | logo, menu | template | modelo |

What is not translated: the content of a document, the name that the owner gives the wiki and the labels of its menu, the names of products and formats, the blank document that a new one starts from, and what the server says (see the known limits in [the roadmap](roadmap.md)). Excalidraw and draw.io are told the language and speak it. The palette of BPMN, the search of the text editor and the player of lonely-chart speak English.

`apps/web/test/words.test.ts` reads the source of the screens and refuses a sentence without its Portuguese, an entry that no screen says, and an entry whose names between braces or tags differ from those of its key. It finds a sentence by its place, so the first argument of `t` and `rich`, and the two forms of `plural`, are written there between double quotes, never as a variable.

A third language enters in three places: its code in the type `Language` and its row in the table `LANGUAGES` of `words.ts`, with its own name, its locale and its dictionary; a file `words.<code>.ts` with the same keys as `words.pt.ts`; and that dictionary in the test, which then holds it to the same rules. The switch shows every language of the table. A language that counts in more than two forms, such as Russian, needs `plural` to take one sentence for each form first.

## The sidebar

The mark and name lead to the first page. Search is below them. Command-K or Ctrl-K focuses the field and opens the menu on a phone. Enter closes the drawer to show the results.

*   **Favorites** shows the first five marked documents in title order, a count and a way to expand the list. An empty list explains how to pin the first document.
*   **Documents** starts with the documents at the top level, then folders. The heading and **New** stay in reach while the tree scrolls. The current document has an accent bar and a heavier name in both lists.
*   **Shortcuts** groups links chosen by the owner, recent changes, review, notices, the notebook and the graph. The closed group shows the total of pending reviews and unread notices. Each list has its own count inside.
*   **Administration** opens an overview with upkeep and import and export. People who manage the wiki also see access and settings. A smaller navigation replaces the tree here and includes a way back to the wiki.
*   The account, theme and sign-out controls stay at the foot. On short screens the whole navigation scrolls. On phones **Menu** opens a dialog, and Escape closes the expanded shortcuts first, then the dialog.

## Moving documents

Drag a document from Favorites or Documents to a folder name. The Documents heading becomes **Top folder** during a drag. Drop there to move to the root. On a touchscreen or with the keyboard choose **Move** on the row or in **More actions** on the document. Pick an existing folder or enter a new path with the filename and its extension.

Dropping opens a preview. For a typed destination choose **Preview**. Review the old and new paths, expand each affected document to compare its references and choose **Confirm move**. **Edit** returns to the destination. Cancel or Escape leaves the documents in place. If any edit needs approval, **Confirm and propose** submits the whole change for review. Unsaved work needs to be finished first.

## Expanded reading

**Expand view** or **E** hides both sidebars and gives the document the available width. Choose **Restore layout** or press Escape to bring them back. **F** switches the browser to full screen when supported. **P** starts the slide presentation. The reading shortcuts leave text inputs, selected text, menus and open dialogs alone.

## Presentation mode

Choose **Present** on a published page, image or diagram. Anyone who can read it can present it. The modal uses the current version and keeps the original reading position. Comments, editing controls and personal highlights stay on the reading page.

A page starts with its title and introduction. A level-one or level-two heading starts a slide. A horizontal rule on a line of its own can divide a section. Long sections continue between complete blocks. Large tables, code, formulas and figures keep their structure and can scroll. The overview lists slide titles and excerpts. Links to a heading or a footnote in the presentation jump to the corresponding slide.

Use the arrows, Space, Page Up and Page Down, or swipe horizontally. Home and End reach the first and last slides. **O** opens the overview. **F** toggles full screen in browsers that allow it. Escape closes the overview or presentation. A browser in full screen may use the first Escape to leave full screen.

## The assistant

The floating **AI assistant** button opens a panel at the right of the document. On a phone it fills the screen. A native dialog keeps the keyboard inside and Escape closes it. The top row holds the current scope and model, and the message field stays at the bottom. **New conversation** starts with the open page when possible. A larger preview uses the wiki's comparison of lines and diagrams. [How an answer becomes a proposal](assistant.md).

## The name, the logo and the menu

**Settings**, under **Administration**, is for the owner alone. It holds what makes the wiki belong to its people, and saves all of it with one button.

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

Above the title, the folders and the file. Under it, the kind, who created the document and who edited it last. Then the actions, the first of them Edit, with **Follow** and **Favorite** among them, and **More actions** for scheduling a review, moving, printing and deleting when available. The connections, the headings and the history (who created it, who edited it last, the last change and the number of revisions) are at the right, and go below the text when the screen is narrow.

## Highlights and words that a conversation is about

A reader marks a page as a reader of books marks one, and a doubt is asked where it arises.

*   **Selecting words of a page opens three actions under them:** Highlight, Add a note, Comment. They open under the selection, since a phone shows its own menu above it. Nothing opens for a selection of white space, and a selection of more than 2,000 characters is asked to be shorter.
*   **Three marks, three shapes,** so that none depends on a color. The highlight of the reader is filled. Words that several people highlighted have a dotted line under them and a small number before them: how many people did. Words that a conversation is about have a solid line.
*   **A highlight and its note are private.** The box that takes the note says so, and the one that takes a comment says that everyone who reads the page sees it. The two are told apart before the person writes, because a note written as if it were private and then shown would be a betrayal.
*   **How many, never who.** A passage is underlined for everyone once three people highlighted it (the installation may choose another number, never fewer than two). The box of an underlined passage says how many did, offers **Highlight it too**, and names nobody.
*   **A mark opens with a click, or with Enter when the keyboard is on it.** The keyboard stops once at each highlight, underlined passage and commented passage. The box takes the keyboard, and Escape closes it and returns the keyboard to the mark.
*   **The margin lists the highlights of the reader in this page,** each a way to its mark without a pointer. A highlight whose words left the page stays in the list, says so, and can be removed: the note may still matter.
*   **Notebook,** in Shortcuts, holds every highlight and note of the person, page by page, as the notebook of a reader of books does. Each one has **Open in the page**, which goes to its place in the text and puts the keyboard on it, and the words of the passage lead there too. The link is written out because words that only look like a quotation do not say that they lead anywhere.
*   **A note is written where it is read.** In the notebook, **Add a note** and **Edit the note** open the field under the passage, Ctrl or Cmd with Enter saves, and Escape leaves it. A note saved empty is no note.
*   **The notebook shows everything or only the notes,** and a field finds words in a passage, in a note or in the title of a page, without minding capitals or accents. The line above always counts the whole notebook, so a filter never makes it look smaller than it is.
*   **Remove takes a highlight out of the notebook at once and offers Undo in its place,** with the keyboard on it. Nothing is asked first, because a question before every removal is answered without being read. The highlight leaves the wiki when the person leaves the notebook or closes the page, and until then Undo brings it back as it was, with its note and its day. So another page may still show the mark for the moment that the notebook stays open.
*   **Export as Markdown writes what the notebook shows now to a file,** with the filter and the words sought applied: a heading for each page, each passage as a quotation, its note, and a link to its place with the day. What the person wrote is written as text, so a note that begins with `#` is not a heading in the file. The file is made in the browser, and nothing is sent anywhere.
*   **The margin of a page ends its list of highlights with Open the notebook,** so that a person who has just highlighted finds where the highlight is kept.
*   **A conversation about some words opens with those words,** and **Show in the page** goes to them. When they are no longer in the page, the conversation says so and stays.
*   **After an `@`, the field of a comment offers the names of the people,** since a name is written whole for the person to be told. The arrows choose, Enter or Tab takes the name, Escape closes the list. A mention is in heavier type in the comment.
*   Selecting words needs a pointer, a finger, or the caret of the browser. A highlight is in the text of a page: a diagram has none.

## A page that is read again, and how often it is opened

A wiki is trusted while its pages are true, and nobody knows which ones still are. Two small things help.

*   **A page may name the day by which someone reads it again.** **Review**, in the margin, shows the day and lets whoever writes set it, change it or take it away. The day is written in the front matter of the page as `review: 2027-03-01`, so it travels with the page in an export and an agent can set it.
*   **When the day passes the page says so above its text:** "This page was to be read again by 11 Dec 2026. It may be out of date." A reader is told before reading, and whoever writes has **I read it again** beside the sentence, which sets the next day, six months ahead unless they choose another.
*   **Setting the day is a change like any other.** It has an author in the history, a proposer proposes it, and whoever follows the page is told. The message of the change says the day.
*   **Upkeep opens with what waits:** the pages to read again, the latest first, each with how late it is in words and in the color of a warning, then what nobody changed in a year and that no day covers.
*   **The line above the text shows the number of words and estimated reading time.** If the end is below the screen, a bar follows the scroll position and shows a percentage and the time left. It reaches the end with the text, before any comments. It stays off paper.
*   **The margin says how many times the document was opened in the last 30 days,** and the upkeep lists the ten opened most and, after 90 days of counting, what nobody opened. Before those 90 days the list says since when the wiki counts, instead of calling every page unread.
*   **A count, never a name.** No screen says who opened a page, because the wiki does not keep it. The upkeep says so under the lists.

## Groups and rules, in Access

*   **Two sections, in the order of the work:** first **Groups**, then **Rules for folders and pages**, since a rule names groups. Each is a table of what exists over one form, as the rest of **Access**.
*   **A rule is read as a sentence in its row:** the folder or the page, "Only these read it" or "Everyone reads it, only these change it", and who, starting with "the owner", who is in every rule.
*   **The form asks one thing in the words of the effect,** not "read" and "write": "Only some read it. For the others it is as if it did not exist." and "Everyone reads it, and only some change it. The others propose, and one of these decides."
*   **Removing a group asks once more, in the row, with a button that names the group,** and says what stays: "The rules that name it stay, without it." Removing a rule does not ask, since adding it again is one form.
*   **A page under a rule says so beside its author,** with a lock: "Only some people read this", "Only some people change this". It does not say who; the owner gets **See the rule**, which opens **Access**.
*   **Where a person may not publish, the screens offer what they can do.** The editor has **Propose** in place of **Publish**, and a proposal that someone else decides says "Only some people change `path`. One of them decides this proposal." in place of the buttons, so nobody presses a button to learn that it is refused.

## Before the screens start

A public page arrives with its text already in it ([how](architecture.md#what-a-reader-without-scripts-gets)), and the screens draw over it a moment later. What a person sees in that moment follows these rules:

*   **Everything is where it will be.** The name and the logo that the owner gave the wiki (or "lonely-wiki" and the mark), the folders and the file, the title, the line under it and the text are in the same elements, with the same classes, as the screen of a document. The line of the actions is empty and as tall as one row of them, 51 pixels, so the text does not move when the actions arrive.
*   **Nothing is there that does nothing.** There is no search field, no list of documents and no button before the script that makes them work. A reader without scripts sees one quiet sentence in the sidebar, which says that the list, the search and the diagrams need JavaScript.
*   **A figure is a line that leads to it.** A diagram or a story is its title, as a link to its document, and its kind. It has the frame of a figure, so the reader knows that something is drawn there.
*   **The theme is the one of the system.** The choice of a person is kept in the browser and only a script reads it, so before the script the page follows `prefers-color-scheme`. Both blocks of dark tokens in `styles.css` hold the same values, and a test compares them.

Two things still change when the screens start. A person who is signed in sees the actions fill the line, and on a phone, where they need three rows, the text goes down once. A person who chose a theme that is not the one of the system sees the system's first.

## On paper

Every document prints, from the menu of the browser or from **More actions** then **Print**. The button opens the print dialog of the browser, where "Save as PDF" makes the PDF. It is there for a visitor too, since printing changes nothing.

*   **Paper is light.** The dark tokens are inside `@media screen`, so a sheet never gets a dark ground, which would spend ink and read badly.
*   **What cannot be pressed is left out:** the sidebar, the actions, the buttons, the Menu button of a phone, the form of a comment and the column at the right. The comments themselves are printed, since they are text.
*   **The text has the whole width** of the sheet, between margins of 18 and 16 millimeters.
*   **What is one thing stays whole** where the browser allows it: a figure, an image, a row of a table, a block of code, a formula, a quotation, a comment. A heading stays with what it heads, and the head of a table returns on each sheet.
*   **Nothing is cut at the side.** A long line of code wraps and a wide table is a table again, since paper does not scroll.
*   **An outside link says its address** after its words, smaller and quieter, because paper follows no link. A link whose words are its address says it once. A link inside the wiki stays as its words: the address would only repeat the title.
*   **A lonely-chart story is a line** that says where it plays. It is a frame that moves, and one still picture of it would tell little.
*   **A diagram is drawn for paper first.** A diagram is drawn for its theme. In the dark theme, **Print** draws the page in the light one, waits for each diagram, opens the dialog, and returns to the dark theme when the dialog closes. Printed from the menu of the browser instead, there is no time to draw again: a diagram keeps the dark ground on which it reads, and a draw.io diagram, whose frame the wiki cannot ask for its ground, is a line that names the button.

## Writing a text together

Two people who open the same page to edit are in the same text. Nothing is asked and nothing is turned on.

*   **The line under the bar says who else is here,** each name beside a small square in the color of that person's cursor in the text. The name is what tells who it is; the color only ties the name to the cursor. While a person writes alone the line is not there.
*   **The cursor and the selection of each person are drawn in the text** in their color. The name appears over a cursor when the pointer is on it.
*   **Undo takes back one's own words only.** Taking back what someone else just wrote would look like the text fighting them.
*   **Saving is one person's act, and everyone is told.** Whoever presses **Publish** or **Propose** gives the message and is the author of the change. The others read in the line "Bia published this text. You go on from that version.", and their own **Publish** waits until something new is written, unless a file that they attached or a document that they made still waits in their browser. The line is a status for a screen reader, so it is said without taking the keyboard from the text.
*   **Closing the editor discards nothing while others are in the text,** so the button says **Leave** and not **Discard**. The last person to close it does discard, and the button says so. It also says **Discard** to someone whose attached file still waits, since that file is in no text and goes with the editor.
*   **A file is saved by who attached it.** It waits in that person's browser, and the others see its embed, which names no document yet. When someone else saves first, the published page embeds nothing until the person who attached the file saves. Their editor still names the file, their **Publish** and **Propose** stay enabled, and that save is a change with the file alone. Without this, the file was lost with no word: the text was the published one, so nothing could be saved, and the button said **Close**.
*   **A connection that drops says what to do:** go on writing. The words join the others' when it returns, and saving waits until then, because a save made meanwhile would not carry what the others wrote.
*   **A draft is never dropped silently.** The browser keeps a draft of a text that a person writes alone, as before. While others are in the text it keeps none: the text is with them, and a copy would be one more version of it. A draft goes on when nobody wrote in the text since. When others did, the text of the session is shown, and a notice offers **Copy my draft** and **Forget it**.
*   **Closing the tab is leaving.** The text stays with whoever is still in it. When the last person closes the editor or the tab, the unsaved text goes, and the browser asks first, as it does for any unsaved text.
*   **When a session cannot open, the editor opens as it always did,** after four seconds at most, and saving joins the versions as before. Writing together is something the wiki adds, not something the editor depends on.
*   A drawing is edited by one person at a time, and so is a document that does not exist yet.
*   **Make it a document is offered only to someone who writes the page alone.** The document waits in one browser until the page is saved, and the text is everyone's: the others would see the embed of a document that none of them holds, and could publish it. So the button leaves the line of each diagram while the line under the bar names someone else, and returns when they leave. Someone who arrives after a document was made sees its embed. When they save first, the page embeds nothing until the person who made the document saves: that person's editor still names the document, and its **Publish** does not wait for something new to be written.

## Following and notices

A person chooses what they are told about, and reads it in one place.

*   **Follow**, among the actions of a document, turns into **Following**. Pressing it again stops. When the person follows the folder of the document, or the whole wiki, the button says **Following** and leads to **Notices**, where that is changed: stopping there would be a surprise on the page of one document.
*   **Notices**, in Shortcuts, carries the number that was not read. Each notice is a sentence with who did what to which document, the message of the change or the words of the comment, the day, and a link to the change. One that was not read has a mark at its side, heavier words, and the words "Not read" for a screen reader, so it does not depend on color.
*   **Mark as read** is on each notice, and **Mark all as read** above the list. Opening the screen marks nothing: a person who only glanced still has the count.
*   **What you follow** lists the folders and the documents, each with **Stop following**, and takes a folder by its name or the whole wiki.
*   **By email** says where the message goes and lets the person turn it off. Without a server of email, or without an email on the access, the screen says so and what to do.
*   Nobody is told about what they did themselves, about a folder they do not read, or twice about one change.

## The second factor

A person adds the code of an authenticator app to their password, in **Your account**, and types it at the sign-in ([how it is used](sign-in.md#a-second-factor)).

*   **It is offered where the password is.** The part **Second factor** is under the password in **Your account**, and only for someone who has a password: the code is asked after it. It says in one sentence what it protects against.
*   **One step at a time.** The part shows a sentence and one button. The button opens what it needs: the password, then the QR code and the field for the code. **Cancel** closes it and leaves everything as it was.
*   **Nothing is on until a code is right.** The wiki cannot know that the app read the key until the app proves it, and a factor that was on before that would lock the person out. The screen says so under the button.
*   **The QR code is dark on light in both themes,** with a light margin of four modules. A camera reads nothing else, so this is the one place that does not follow the colors of the theme. It is an SVG of the page, 232 pixels wide, and the same key is under it as text in groups of four, for an app that cannot scan, for an app on the phone that shows the page, and for a screen reader. The groups are apart by a margin and not by spaces, so the key is copied whole.
*   **What is shown once says so.** The recovery codes come in a block of their own, with where to keep them and that the wiki cannot show them again. **I kept them** closes it. The focus goes to the block, since the form that had it is gone.
*   **Changing the protection asks for proof again.** Turning it on asks for the password, new recovery codes ask for a code, and turning it off asks for both. A browser left open is not enough for any of them. Turning it off is in the color of a deletion, since it removes a protection.
*   **The sign-in asks one thing at a time.** After the password, the same card shows one field, for the code. **Use a recovery code** changes the field, **Start again** returns to the email and the password, and a sentence says what to do without the phone and without the codes.
*   **A field for a code** is in the letters of code, offers the keyboard of digits on a phone when only digits fit, and tells the browser that it is a one-time code, so a password manager fills it and nothing remembers it.
*   **A refusal says which one it is:** a wrong code, a code that was used already, a sign-in that took too long, or too many tries, each with what to do next.
*   **In Access** the words **Second factor on** are under the email of a person who has it. It is said in words, never by a color or an icon alone.

## Code, formulas, notes and tasks

Code in a page is colored with four colors and no more: the words of the language, the texts, the numbers and the names being defined. A comment is in the muted color and slanted. Each color reads on the ground of a block of code in both themes, with a contrast of at least 4.5 to 1. A formula keeps the letters of KaTeX, which every reader of mathematics knows, a little larger than the text around it, and a wide one scrolls inside its own line. A note at the foot is smaller and muted, under a divider. A task is an item without its bullet, with a box in its place.

## Editing a diagram where it is read

A diagram lives in one of two places. It is a document of its own, with its name and its versions, which a page embeds with `![[path]]`: the form for a diagram that several pages show, or whose history matters by itself. Or it is written in the text of one page, in a block named by its kind, and changes with that page ([decision 14](decisions/0014-a-diagram-of-any-kind-is-written-in-the-text-of-a-page.md)). Either way its editor opens over the page, so nobody leaves what they were reading or writing. A diagram that started in a page becomes a document in one step, **Make it a document** ([decision 15](decisions/0015-a-diagram-of-a-page-becomes-a-document-with-the-page.md)).

*   **Edit**, in the line under a figure and on the page of a diagram, opens the editor of its kind in a dialog: the canvas of Excalidraw, draw.io or BPMN, or the text of a story or of a Mermaid diagram beside its drawing. A diagram written in the page has the same line as an embedded one: its kind, and **Edit** for whoever may propose.
*   **Publish** or **Propose** saves and closes the dialog. For a document it saves a version of the diagram. For a diagram written in the page it saves a change of the page, with a message, in which only that block differs. The page then draws the new version. When the change waits for a review, a note says so with a link to it, since the page still shows the version of before.
*   **Insert a diagram**, in the editor of a page, asks for the kind and where the diagram lives. **In this page** comes first and asks nothing more: the editor of the kind opens, and **Done** writes the diagram where the cursor is, on lines of its own. Nothing is published until the page is. **As a document of its own** asks for a name, saves the diagram in the folder of the page, and writes its embed. A cursor that never left the start, or that is inside the properties at the top or inside another diagram, puts the diagram after them or at the end of the page.
*   **Without draw.io**, the form says, before the person starts, that nothing draws a draw.io diagram here, and does not open the canvas for one in the page.
*   **When someone else changed the same diagram meanwhile**, nothing is written and the dialog says so. In the editor of a page it offers to replace their diagram or to keep it and put this one after it. Where the page is read it offers to save over the page as it is now, and shows what the other person changed.
*   **A diagram of more than 1 MiB is not written in a page.** **Done** and the save say its size, and the form of **Make it a document** opens under the refusal, with the focus in its path, so the drawing that is on the canvas becomes a document, which takes 8 MiB. In the editor of a page the document then waits for the page. Over the page that is read, a note names the document, and **Publish** or **Propose** saves the page and the document in one change. While someone else writes the page too, the editor of the page only says the size, and that the diagram is drawn as a document of its own.
*   **Make it a document**, in the line of a diagram in the editor of a page, moves the diagram out of the text. The form has one field, the path of the document, already filled with the folder of the page, the name of the page with a word for the kind, and the extension of the kind, as `payments/Refund drawing.excalidraw`. The name is selected, since it is what most people change. A name that is taken gets a number, and a path without an extension gets the one of the kind. All five kinds of diagram have a kind of document, Mermaid among them, so every diagram has the action.
*   **The form refuses a path before anything is written,** in a sentence under the field: a path that the wiki cannot hold, the extension of another kind, a document that exists, a document that already waits for this page, a folder that is closed to the person, and a diagram that the wiki does not take as a document of its kind, with what is wrong with it. **Cancel** and Escape close the form and change nothing, and the focus returns to the button.
*   **On confirm the embed stands where the block was,** on lines of its own, and the caret is after it. The document waits for the page: a notice over the text names it and says that it is saved with the page, in the same change. The preview draws it, and the visual mode shows its card. **Publish** or **Propose** then saves the page and the document as one change, so a person who may only propose sends one proposal with both. **Discard** leaves no document behind.
*   **Put it back in the page,** in that notice, writes the diagram as a block again where its embed stands. When the embed was erased from the text, the notice says that the document is not saved, and offers to put it back where the caret is or to forget it. Undo also brings the block back, and then the notice says nothing.
*   **A document that waits is unsaved work.** **Publish** and **Propose** stay enabled while one waits, the button that closes says **Discard**, and leaving asks. The browser keeps it with the draft, so opening the page again finds both.
*   **Nothing brings a document back into a page.** The text of the document is copied into a block by hand.
*   Escape closes the dialog only when nothing would be lost and the key was not pressed inside the drawing, where it belongs to the tool. A drawing of a document that was not saved stays as a draft in the browser. A diagram of a page that was not saved does not.
*   While the dialog is open, the page under it answers nothing, and the focus returns to the button that opened it. A frame of the page that takes the focus by itself when it finishes loading, as the viewer of draw.io does, gives it back to the dialog.

A comparison of two versions of a page draws each diagram that changed, before and after, side by side, above the lines. In the lines, a drawing of Excalidraw, draw.io or BPMN is one line with its kind and how many lines it has, since its JSON or XML is not read line by line. A Mermaid diagram and a story are compared as text.

An image or another file is chosen from the machine, so it keeps its own screen.

## Files in a page

A page carries pictures and attachments. Each one is a document of the wiki, with its path, its versions and its page, and the text embeds it with `![[path]]`, as it embeds a diagram.

*   **Three ways in, one result.** In the editor of a page, **Attach a file** chooses files from the machine, a picture in the clipboard is pasted in the text, and a file is dropped on the text. The embed goes where the cursor is, or where the file fell, on lines of its own.
*   **Saved with the page.** The files wait in the browser until **Publish** or **Propose**, and go in the same change as the page. A proposal therefore carries the page and its files together, and a reviewer decides them as one. A file whose embed was erased from the text is not saved.
*   **What waits is shown.** A picture is drawn and a file gets its card before anything is saved, in the visual text and in the preview.
*   **Where it goes.** Beside the page, under its own name. A picture from the clipboard has no name of its own, so it takes the name of the page and the moment, `Clearing 2026-12-23 205248.png`. A name already taken gets a number.
*   **A file is not opened by the wiki.** It is shown as a card: the name, what it is, its size, and **Download**. The browser saves it and the tool of the person opens it. An image is drawn.
*   **What is refused is said at once**, above the text: a kind the wiki does not keep, with the list of those it keeps, and a file larger than 6 MiB, with its size.
*   **A file that waits is unsaved work.** A notice over the text names the files that wait and says that they are saved with the page, in the same change. While one waits, **Publish** and **Propose** stay enabled even when the text is the published one, as it is after someone else of the session published it, and leaving the screen asks. The button that closes the editor says **Discard**, also while others are in the text: the text stays with them, and the file does not.
*   **The browser keeps the name of a file that waits, and not the file.** A file is bytes, up to 6 MiB of them, and the storage of a browser has room for a few megabytes in all, which the drafts share. So when the page is loaded again or the editor is closed before the save, the file is gone. The text may still embed it: the draft of someone who writes alone keeps the embed, and so does the text of a session, which is with the others. The editor then names the file, says that the page embeds nothing in its place, and asks to attach it again or to erase its embed. A file that is attached again under the same name takes the embed that is there, and no second one is written. The name is forgotten at the save and at **Discard**. A document made of a diagram of the page is kept whole, since a drawing cannot be chosen from the machine again.

## The visual editor of a page

A page is written as it reads. Its editor has two modes, **Visual** and **Markdown**, in a control of two options in the bar of the editor. Visual comes first, since most people who write a page know no Markdown, and the browser remembers the choice. Both modes show the same text in the same editor: Visual draws it, and Markdown shows it as it is saved, as before. Changing the mode keeps the text, the caret and what can be undone. A Mermaid diagram and a story are text of another kind, with one mode and no control.

| What is written | What Visual draws | The source shows when |
|---|---|---|
| `# Title`, down to six `#` | The heading in its size | The caret is on the line |
| `**bold**`, `_italic_`, `~~struck~~`, `` `code` `` | The words in their form | The caret or the selection touches the words |
| `[words](address)`, `[[Page]]`, `[[Page\|words]]` | The words, in the color of a link and underlined | The caret touches the link |
| `- item`, `1. item` | A dot over the mark, the number as written, and the lines of an item aligned | Always: the mark is on the screen |
| `- [ ] task`, `- [x] task` | A box, which a click checks | The caret touches the brackets |
| `> words` | A bar at the left, in the muted color | The caret is on the line |
| `---` | A rule | The caret is on the line |
| ` ``` ` and the code under it | The code in the mono font on its ground, with muted fences | Always |
| ` ```mermaid `, ` ```excalidraw `, ` ```drawio `, ` ```bpmn `, ` ```lonely-chart ` and the diagram under it | The diagram, with its kind, **Edit**, **Make it a document** and **Remove** in the line under it | Never: **Edit** opens the editor of the kind, and **Markdown** shows the text |
| `![[path]]` | The picture, or a card with the title and the kind of the document | The caret touches the embed. The figure stays under it |
| A table | The table. A click on a cell puts the caret in that cell | The caret is in the table |
| `$a^2$`, `$$` around a block | The formula | The caret touches the formula |
| The properties at the top | A quiet block in the mono font | Always |

*   **Showing the text never changes it.** Opening a page, moving the caret and changing the mode write nothing. Only typing, the toolbar and the box of a task do. A person can therefore open any page in Visual and close it without a change to review.
*   **A mark is hidden only while the caret is away.** So the caret is never beside a character that is not on the screen, and what Backspace erases is always seen.
*   **The font, the measure and the sizes are those of a page**, and there are no line numbers, so a line breaks where it will break for a reader.
*   **What Visual does not draw stays as written**, and nothing is lost: a note at the foot, an image written as `![words](address)`, HTML, and a table inside a quotation or a list. Code is not colored while it is edited.
*   **A diagram written in the page is its figure**, as a reader will see it, and the caret passes over it as over one character. **Remove** takes the block out with one of the empty lines around it, and Undo brings it back. **Make it a document** moves it to a document of its own, which the page embeds ([how](#editing-a-diagram-where-it-is-read)).
*   **In Markdown, a line stands over each diagram of the page**: its kind, how many lines and bytes it has, **Edit**, **Make it a document**, and **Show the text** or **Hide the text**. On a narrow screen the buttons go to a second row. A diagram of more than 20 lines or 2,000 characters starts folded under that line, so a drawing does not push the text of the page off the screen. The buttons are reached with Tab.
*   **An embed that finds no document says so** in its card. A link that finds no page is not marked: the editor does not know every old path that still finds a page, and a wrong mark would be worse than none. The problems are listed when the page is saved.
*   **A link is not followed from the editor.** A click puts the caret in it, as in any text.
*   **A picture comes from this wiki**, and one that waits to be saved is drawn from its own bytes. Nothing in the editor loads from another server.

**The toolbar** is above the text in both modes, since it writes Markdown in either. Mod is Command on a Mac and Control elsewhere.

| Button | Keys | What it writes |
|---|---|---|
| Bold | Mod-B | `**words**` |
| Italic | Mod-I | `_words_`, and `*words*` inside a word, where an underscore says nothing |
| Strikethrough | Mod-Shift-X | `~~words~~` |
| Text or heading, a menu | Mod-Alt-0 for text, Mod-Alt-1 to 3 for a heading | `# `, `## ` or `### ` before the line, or nothing |
| Bullet list | Mod-Shift-8 | `- ` before each line |
| Numbered list | Mod-Shift-7 | `1. `, `2. ` and so on |
| Task list | Mod-Shift-9 | `- [ ] ` before each line |
| Quotation | Mod-Shift-. | `> ` before each line |
| Code | Mod-E | `` `words` `` in a line. Whole lines, or an empty line, get a block between fences |
| Link | Mod-K | Opens the panel of a link |
| Table | | Two columns, with a header row and two rows under it |
| Horizontal rule | | `---` on a line of its own |

*   **A format takes the selection.** Without one it takes the word at the caret, and where there is no word it writes the two marks with the caret between them. The same button takes the format away. With the caret at the end of the formatted words, the button ends the format instead, so that bold, some words, and bold again work as in a word processor.
*   **A button of a block acts on every line of the selection**, and changes a list of one kind into another. The shortcut of a heading, pressed on a heading of that level, makes it text again.
*   **A button is pressed while the caret is in its format**, with a border and a ground, and says so to a screen reader. The menu of the headings shows the level of the line.
*   **Inside code, a formula or the properties** a format means nothing. The buttons are dimmed, say that they are not available, and do nothing. Code stays, to take a block of code away.
*   **Mod-Shift-Enter checks or clears the task of the line**, for whoever does not use a pointer. The boxes are not stops of the Tab key.
*   **The toolbar is one stop of the Tab key.** The arrows, Home and End move inside it, and Escape returns to the text. Alt-F10 goes from the text to the toolbar. A click on a button leaves the caret and the selection where they were.
*   **Two keys changed their meaning in the text of a page.** Mod-K goes to the search everywhere else, and Mod-I selected the syntax around the caret. A link and italic are what these keys mean in every editor of documents.
*   **On a phone** the toolbar takes two rows, its buttons are 40 pixels, and the menu of the headings shows its icon alone.

**The panel of a link** opens under the toolbar, in the page and not in a dialog of the browser. It asks for the words and for where they lead, in one field: the title of a page, which the panel completes from the documents of the wiki, or an address that starts with `https://`, `http://` or `mailto:`. A page is written as `[[Page]]`, or `[[Page|words]]` when the words are not its title, with the path in the place of the title when two documents have that title or the document is not a page, as the completion of `[[` does. An address is written as `[words](address)`. Anything else is refused with a sentence that says what to write. With the caret in a link, the panel is filled with it and has **Remove the link**, which keeps the words. Escape closes the panel and returns to the text.

**The preview is hidden in Visual** until **Preview** is pressed, and the browser remembers that too. The text already reads as the page, and two drawings of the same page side by side would give each half the width, less than the measure of a page on most screens. It stays one button away because it draws what Visual leaves as written: diagrams, stories, colored code and notes. Beside the Markdown it is always there, as before.

## Suggestions beside the text

While a page is written, the wiki says what it knows about the text in a panel at the end of the editor, **Suggestions**. It is a column of four lists, each with how many items it has, and a sentence in its place when it has none, which says what will appear there.

| List | What it shows | What a press does |
|---|---|---|
| **Could be links** | The words that are the name of another document: "settlement" names **Settlement** | **Link** turns the words into a link and keeps them as written. **Link all** does it for every one |
| **Close to what you write** | The documents that speak of the same things as the paragraph where the cursor is, each with the passage that has the words | **Link** writes a link where the cursor is. **Embed** shows a drawing inside the page. A document that the text links to already says so, and offers nothing |
| **To look at again** | A long sentence, a long paragraph, a repeated word, `TODO`, a skipped heading, a picture with no description, sections with no opening, a link to nothing, a title that another page has | **Show it in the text** selects the place |
| **Papers** | Published works for the words that the person types, when the installation asks Crossref | **Cite** puts a mark where the cursor is and the work in a note at the foot of the page |

The rules of the panel:

*   **Nothing changes without a press.** A suggestion is a line in a list. The text is the person's, and the wiki writes in it only what a button names.
*   **It follows the pause, not the key.** The lists are read again half a second after the person stops, so nothing moves under the eyes of who is typing.
*   **A suggestion says its rule.** "A sentence of more than 40 words", never "this could be clearer". The person can check it, and can disagree.
*   **The switch counts.** The button **Suggestions**, in the bar of the editor, shows how many links and places wait, also while the panel is closed. The panel is open from the start in a window of 1,200 pixels or more, closed in a narrower one, and then as the person left it.
*   **On a phone** the panel takes the lower half of the editor, in the place of the preview.
*   **Papers leave the wiki, and the screen says so.** Under the field: "These words go to Crossref, a public index of published works. Nothing else of the wiki is sent." Nothing is asked before the press on **Search**.

A citation has one plain form: who, when, what, where, and the address that finds it. The note is named after the first author and the year, as `[^lima2021]`, so the Markdown stays readable.

Only a page has the panel. A drawing and a story have no prose to read.

## A Mermaid diagram

A Mermaid diagram keeps the look of Mermaid, as a sketch of Excalidraw keeps its own: its default theme on the light ground and its dark theme on the dark one, changed with the switch of the wiki. Its author can name another theme in the diagram. It sits in the same frame as every figure, in the middle, laid out for the width it has. Its letters are Mermaid's, since Mermaid measures them to size the shapes. No rule of the wiki reaches inside the drawing: the rules of the graph name the stage of the graph, because both call their shapes `node` and `edge`.

## The graph

*   The graph fills the space between the controls and the legend. The shapes and their labels sit on a faint grid. Only the details of a document float over the picture.
*   A page is a circle and a diagram is a square. The size grows with the number of connections. Documents without connections sit in rows below the others.
*   A plain link is a thin line, an embed is dashed and a relation with a name is darker. Under the pointer or keyboard focus the connections turn blue, arrows show their direction, named relations show their names and the rest fades.
*   Labels stay the same size through zooming. The central document and then those with the most connections get first choice of space. If a name would cover another name or a shape, zoom in, search or focus the shape to see it.
*   Select a label to open its document. Select a shape with the pointer, Enter or Space to keep its details open, including the path and counts of incoming and outgoing links. **Open** goes to the document. **Explore links** shows the graph around it. Escape closes the details.
*   **Find in graph** matches a title or path in the current view. The up and down arrows move between matches. Enter opens the details.
*   Drag to move, turn the wheel to zoom around the pointer or use the zoom buttons beside the current scale. **Show the whole graph** fits the current graph again.

The only motion is the fading of the graph, of 120 milliseconds, and it stops when the system asks for less motion.
