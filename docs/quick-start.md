# Quick start

This guide gets a private wiki++ running on your computer, signs in the first owner and publishes a first linked page. For a shared installation with HTTPS and backups, use [Put the wiki online](online.md).

[Take the visual tour](visual-tour.md) to see the card payments example. The steps below start a separate wiki for your own pages.

## Before you start

Install:

* Node.js 22.18 or later and pnpm
* Rust 1.100 through `rustup`; the repository's `rust-toolchain.toml` selects it
* A C compiler
* Docker, or a PostgreSQL database of your own

The first build compiles the web application and the Rust server, so it can take a few minutes.

## Run the wiki

From the repository root:

```bash
pnpm install
pnpm start
```

For a remote PostgreSQL database use [verified TLS](online.md#postgresql-over-tls). When `DATABASE_URL` is not set, the start command runs PostgreSQL in a Docker container named `lonely-wiki-db` on `127.0.0.1:54332`. The database remains there between starts.

The log prints the local address, normally `http://127.0.0.1:4780`. On the first start it also prints a private owner link:

```text
wiki++ is at http://127.0.0.1:4780
Sign in as the owner: http://127.0.0.1:4780/sign-in#lw_…
```

Open the complete owner link in a browser. Choose an email and password. The link stops working after that, and you use the ordinary sign-in page on later visits.

Treat the owner link like a password. If the owner loses access on a local installation, run `pnpm start --sign-in`. This creates a new link and deliberately ends the owner's sessions, password and second factor.

For an installation that other people can reach, use HTTPS and follow the [online installation guide](online.md). Do not expose the local HTTP server to a network.

## Write the first page

1. Choose **New** beside **Documents**.
2. Keep **Page**, enter `Welcome`, and choose **Start writing**.
3. Write a title and a little context, for example:

   ```markdown
   # Welcome

   This wiki records how our team works. Start with [[Ways of working]].

   ## First steps

   - Search before creating a page.
   - Link decisions to the pages they affect.
   - Explain why a change was made.
   ```

4. Describe the change in **What changed and why**, then choose **Publish**.

The new `[[Ways of working]]` link is shown as missing until that page exists. Follow it and choose **Write it**, or create the page with **New**.

Every publish creates a revision. Open **History** on the page to compare revisions or restore an earlier one. Restoring adds another revision; it does not erase history.

## Find and keep useful pages

Use the search field in the sidebar, or press `Ctrl+K` on Windows and Linux or `Command+K` on macOS. Search only returns documents you may read. A query such as `tag:operations` finds pages with that tag.

Open a document and choose its star to add it to **Favorites**. Favorites belong to your account and appear above the document tree. Choose the solid star again to remove one.

In the sample wiki, a search for `ac` finds **Acquirer**. Your own wiki will show results from its published pages.

[![Search results for ac show Acquirer first, with matching words highlighted.](assets/tour/search.jpg)](assets/tour/search.jpg)

## Present a page

Open a saved page or diagram and choose **Present**, or press `P` while reading. During the presentation:

| Action | Keys |
| --- | --- |
| Next slide | Right, Down, Space or Page Down |
| Previous slide | Left, Up or Page Up |
| First or last slide | Home or End |
| Slide overview | `O` |
| Full screen | `F` |
| Close overview or presentation | Escape |

Level-one and level-two headings and horizontal rules create slide boundaries. Long sections split between complete blocks, so code, tables, formulas and diagrams stay intact.

## Invite another person

Open **Administration → Access**. Choose **Person**, enter a name, role and email, then create the access. If email is not configured, copy the one-time sign-in address and send it privately to that person. The roles available for a new person are:

* **Reader:** reads shared content.
* **Proposer:** reads and sends changes for review.
* **Editor:** publishes and reviews proposals.

The first account is the owner. It manages the installation, access and all content; creating another access does not transfer that role.

The [sign-in and access guide](sign-in.md) explains passwords, identity providers, groups, closed folders and public reading.

## Explore next

* [User guide](user-guide.md): pages, diagrams, search, collaboration, publishing and personal tools
* [Personal notes](personal-notes.md): private notes and selective sharing
* [Linked notes and spaced repetition](study.md): a private Zettelkasten and review cards
* [AI assistant](assistant.md): questions, drafts and proposals that remain under human review
* [Put the wiki online](online.md): HTTPS, backups, updates, email and storage
