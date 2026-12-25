# Put the wiki online

The wiki is a web server. On your machine it serves only you. This page puts it at an address of its own, such as `https://wiki.example.com`, where people and agents use it from a browser. Nothing is installed on their machines.

## What you need

*   A server with Linux and Docker with Compose, x86-64 or ARM. While it runs, the wiki uses about 600 MiB of memory, most of it for draw.io, so 2 GiB is comfortable. Building the image needs more: see [Build somewhere else](#build-somewhere-else).
*   Two names that point to that server, such as `wiki.example.com` and `drawio.example.com`. The second one is for the draw.io of the wiki. It is apart so that draw.io never gets the cookie of a session.
*   The ports 80 and 443 open. Caddy uses them to get the certificates and to renew them.

## Start it

Until the first release, the wiki is in the branch `develop`. The repository is private, so the server needs a key that reads it, or the files sent from your machine: `git archive develop | ssh server 'mkdir -p lonely-wiki && tar -x -C lonely-wiki'`.

```bash
git clone --branch develop https://github.com/ortisun/lonely-wiki.git
cd lonely-wiki/deploy
cp .env.example .env      # write the two names, your name and a password for the database
docker compose up -d --build
docker compose logs wiki
```

The log ends with the address of the owner:

```
lonely-wiki is at https://wiki.example.com
Sign in as the owner: https://wiki.example.com/sign-in#lw_…
```

Open it, write your email and choose a password. The address stops working, and from then on you sign in as anyone does. [Sign in](sign-in.md) says how to invite people and how to let anyone read.

## What runs

```mermaid
flowchart LR
  people([People and agents]) -->|HTTPS| proxy[proxy<br/>Caddy]
  proxy --> wiki[wiki]
  proxy --> drawio[drawio]
  wiki --> postgres[(postgres)]
  backup[backup] --> postgres
  backup --> files[deploy/backups]
  wiki -.->|when you name one| bucket[(a bucket of S3 or R2)]
```

Only the proxy answers the internet. The database is in a network without a way out. The wiki runs as a user without rights, over a disk it cannot write, except its own volume and `/tmp`.

The wiki knows its address as `WIKI_URL`, which this installation makes from `WIKI_HOST` in `.env`: `https://wiki.example.com`. When the owner [lets anyone read](sign-in.md#without-signing-in), the wiki writes that address in the canonical link of each page, in `/sitemap.xml` and in `/feed.xml`, so that a search engine and a reader of feeds get addresses that work from anywhere. If people reach the wiki by another name than `WIKI_HOST`, those addresses lead to the wrong place: keep the two equal. The test wiki of the example, started with `WIKI_URL=https://wiki.example.com` on port 4802, says:

```console
$ curl -s http://127.0.0.1:4802/robots.txt | tail -1
Sitemap: https://wiki.example.com/sitemap.xml
```

The proxy needs no rule for it: `/robots.txt`, `/sitemap.xml` and `/feed.xml` are addresses of the wiki like the others.

## Backups

The service `backup` writes one copy of the database a day in `deploy/backups` and keeps the last 14 (`BACKUPS_KEPT` in `.env`). A copy has everything: pages, versions, comments, people. **Those files are on the same disk as the wiki. Copy the folder to another machine**, for example with `rsync` from there, each day. A copy holds every closed folder too, so keep it as private as the wiki.

```bash
docker compose run --rm backup once                            # a copy now
docker compose stop wiki                                       # to put one back
docker compose run --rm backup restore wiki-2026-12-16T104958Z.dump
docker compose start wiki
```

Restoring replaces what the database has. When the file does not fit, nothing changes.

## Send email

With a server of email, the wiki writes to whoever follows something, sends the address of a new person, and lets someone who forgot the password ask for a new address. Any provider of SMTP works. Write in `.env`:

```bash
SMTP_URL=smtps://user:password@mail.example.com      # smtps:// is TLS from the start, on port 465; smtp:// with port 587 starts plain and upgrades
MAIL_FROM=Wiki <wiki@example.com>
```

Then `docker compose up -d wiki`. The log no longer says `the wiki sends no email`. To try it, give access to a person with your own email and leave the box to send checked.

A character of the password that is not a letter or a digit is written as in an address: `@` is `%40`, `:` is `%3A`. When a message fails, **Upkeep** shows why.

## Keep the files in a bucket

Images and attachments are in the database unless you name a bucket. With many of them, a bucket keeps the database small and its copies fast. Any service that speaks the language of S3 works.

1.  Create a private bucket, and a key that reads and writes only that bucket.
2.  Write the settings in `.env`:

    | Service | `FILES_URL` | `FILES_REGION` |
    |---|---|---|
    | Cloudflare R2 | `https://<account>.r2.cloudflarestorage.com/<bucket>` | `auto` |
    | Amazon S3 | `https://<bucket>.s3.<region>.amazonaws.com` | the region, such as `eu-west-1` |
    | Backblaze B2 | `https://s3.<region>.backblazeb2.com/<bucket>` | the region, such as `us-west-004` |
    | MinIO, of your own | `https://minio.example.com/<bucket>` | `us-east-1` |

    `FILES_KEY_ID` and `FILES_SECRET` are the two halves of the key. A path after the bucket, such as `…/<bucket>/wiki`, is a folder inside it.
3.  Start the wiki again and read the log. It says `Images and files are kept at <address>`.

    ```bash
    docker compose up -d wiki
    docker compose logs wiki
    ```
4.  Move there what the database already had. It can run again: it moves only what is left.

    ```bash
    docker compose exec wiki node apps/server/src/main.ts --files-to-storage
    ```

From then on the wiki reads the bucket and gives each file to the browser. The bucket stays private, and nobody gets an address of it.

**The copy of the database no longer has the files.** Turn on the versions of the bucket, or copy it to another place, as you copy `deploy/backups`. The wiki never deletes from the bucket, because an old version may read any file. If you take the settings away, the files that went to the bucket cannot be read until you put them back.

## Update

```bash
docker compose run --rm backup once
git pull
docker compose up -d --build
```

The wiki changes its tables by itself when it starts. To go back to the version before, restore the copy too.

## When something goes wrong

| What happens | What to do |
|---|---|
| The browser says that the certificate is not valid | `docker compose logs proxy`. Usually a name does not point to the server yet, or the port 80 is closed |
| The wiki does not answer | `docker compose ps` and `docker compose logs wiki`. `https://wiki.example.com/health` answers `ok` when the wiki and its database work |
| `password authentication failed` in the log | PostgreSQL keeps the password of its first start. Put that one back in `.env` |
| A picture does not open, and the wiki says `The storage of files … answered 403` | The key does not read the bucket, or `FILES_REGION` is not the region of the bucket. The message carries what the service answered |
| The wiki says `The storage of files … does not have this file any more` | The object was deleted in the bucket. Put it back from the copy of the bucket, under the same name |
| Two people edit the same page and do not see each other | The connection that carries the text (`/api/together`, a WebSocket) does not pass. The Caddy of this folder carries it. Another proxy, or a firewall in front, has to let the `Upgrade` header through. Each person still writes and saves, and the wiki joins the versions |
| **Upkeep** says `The email was not sent` | The reason follows it. Usually the user or the password of `SMTP_URL`, or a sender in `MAIL_FROM` that the provider does not accept |
| You lost your password, or the phone with your second factor | `docker compose exec wiki node apps/server/src/main.ts --new-owner-address` writes a new address for the owner. It forgets the password and turns the second factor off |

## Build somewhere else

The image has the command line of lonely-chart, which is compiled from its source, and that asks for more memory than the wiki. On a small server, build on your machine and send the result. Say the kind of processor of the server:

```bash
docker compose build wiki
docker save lonely-wiki | gzip | ssh server 'gunzip | docker load'
ssh server 'cd lonely-wiki/deploy && docker compose up -d --no-build'
```

When the two processors are not the same, put `DOCKER_DEFAULT_PLATFORM=linux/amd64` before the first command. It takes much longer.

`LONELY_CHART_SOURCE` in `.env` names another source of lonely-chart: a folder, or an address of git with a branch or a tag.

## With the server in Rust

The server is being written again in Rust, and this page describes the Node server, which runs the wiki. The Rust server has an installation of its own beside this one, for the day it takes that place: `deploy/compose.rust.yml`, with the same `.env`, the same `Caddyfile`, the same backup and the same names for the services and the volumes.

```bash
docker compose -f compose.rust.yml up -d --build
docker compose -f compose.rust.yml logs wiki
docker compose -f compose.rust.yml exec wiki lonely-wiki --new-owner-address
```

It was started whole on a machine of tests, over HTTP and without a name of its own, and has not run on a server: [the installation](server-in-rust.md#the-installation) says what was done and what was not. Its image is half the size of this one and has no Node in it ([the image](server-in-rust.md#the-image)), and the wiki in it holds 8 MiB of memory at rest where this one holds 147 ([what it costs on Linux](server-in-rust.md#what-it-costs-on-linux)). Building it compiles the server too, which a server with 2 GiB does only just: [build somewhere else](#build-somewhere-else).
