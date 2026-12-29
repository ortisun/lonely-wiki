# Put the wiki online

The wiki is a web server. On your machine it serves only you. This page puts it at an address of its own, such as `https://wiki.example.com`, where people and agents use it from a browser. Nothing is installed on their machines.

For a cluster, follow [Install on Kubernetes](kubernetes.md).

## What you need

*   A server with Linux and Docker with Compose, x86-64 or ARM. At rest the five services held 490 MiB of memory when they were measured: draw.io 283, PostgreSQL 91, Caddy 53 and the wiki 63. Under load the wiki itself reached 123 MiB, with fifty sessions of writing together open, and its PostgreSQL 296 MiB with the files it holds in memory ([what a small server needs](server-in-rust.md#what-a-small-server-needs)). So 2 GiB is comfortable, and one processor is enough for a team. The wiki and its PostgreSQL alone ran in 480 MiB with one processor, which a server of 512 MiB has, but not with draw.io beside them: it held 283 MiB at rest. Building the image needs more: see [Build somewhere else](#build-somewhere-else).
*   Two names that point to that server, such as `wiki.example.com` and `drawio.example.com`. The second one is for the draw.io of the wiki. It is apart so that draw.io never gets the cookie of a session.
*   The ports 80 and 443 open. Caddy uses them to get the certificates and to renew them.

## Start it

Use [wiki++ 0.3.0](https://github.com/ortisun/wiki-pp/releases/tag/v0.3.0) with the [matching chart++ build](#chart-compatibility). Set `LONELY_CHART_SOURCE` to a local checkout of that revision if the build cannot reach GitHub. For an existing installation, follow [Update](#update) before starting the new server.

```bash
git clone --branch v0.3.0 https://github.com/ortisun/wiki-pp.git
cd wiki-pp/deploy
cp .env.example .env      # write the two names, your name and a password for the database
docker compose up -d --build
docker compose logs wiki
```

On the first start, the wiki creates the administrator named by `WIKI_OWNER` with the owner role. A normal restart keeps the account and its credentials. Use **Administration → Features and AI** to configure public reading, MCP and chat. To manage encrypted provider credentials, supply [the installation master key](assistant.md#installation-master-key).

The log ends with the address of the owner:

```
wiki++ is at https://wiki.example.com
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

Only the proxy answers the internet, and it starts when the wiki is healthy, which is when the wiki and its database both answer. The database is in a network without a way out. The wiki is one program, `wiki-pp`, in an image without Node ([the image](server-in-rust.md#the-image)). It runs as a user without rights, over a disk it cannot write, except its own volume and `/tmp`. Every secret comes from `.env`.

**What was run, and what was not.** The whole installation was started on 2026-12-25 on a machine of tests, over HTTP and without a name of its own: the sign-in of the owner, a change, two people writing together through the proxy, an agent, a backup that was restored, a new address for the owner. It has not run on a rented server, and the certificates of Caddy, draw.io behind its own name, a bucket, an email server and an identity provider were not part of that trial ([the installation](server-in-rust.md#the-installation)).

The wiki knows its address as `WIKI_URL`, which this installation makes from `WIKI_HOST` in `.env`: `https://wiki.example.com`. When the owner [lets anyone read](sign-in.md#without-signing-in), the wiki writes that address in the canonical link of each page, in `/sitemap.xml` and in `/feed.xml`, so that a search engine and a reader of feeds get addresses that work from anywhere. If people reach the wiki by another name than `WIKI_HOST`, those addresses lead to the wrong place: keep the two equal. The test wiki of the example, started with `WIKI_URL=https://wiki.example.com` on port 4802, says:

```console
$ curl -s http://127.0.0.1:4802/robots.txt | tail -1
Sitemap: https://wiki.example.com/sitemap.xml
```

The proxy needs no rule for it: `/robots.txt`, `/sitemap.xml` and `/feed.xml` are addresses of the wiki like the others.

## PostgreSQL over TLS

For a remote database, set `DATABASE_URL` in the server's secret store. Use the
DNS name on the server certificate. Percent-encode special characters in the
username, password and paths. For example, with a public certificate use

```text
postgresql://wiki:PASSWORD@db.example.org:5432/wiki?sslmode=verify-full&application_name=wiki-pp
```

Database TLS is available from **0.3.0**. It applies to startup
migrations, normal requests and every new connection in the pool. No schema,
role or permission change is needed for TLS. HTTPS on the public website and
TLS between the wiki and PostgreSQL are separate settings.

| URL parameter | What the wiki does |
|---|---|
| `sslmode=verify-full` | Require TLS, a trusted certificate chain and the correct server name. Recommended for production |
| `sslmode=require` | Same checks as `verify-full` in wiki++. A server without TLS is refused |
| `sslmode=prefer` or omitted | Try TLS first. A server that declines TLS can use plaintext. An invalid certificate fails the connection |
| `sslmode=disable` | Use plaintext. Reserve this for an isolated local connection |

The server uses the built-in Mozilla roots by default. If a provider supplies
a private CA, mount the PEM bundle read-only where the wiki process can read it.
Use the path **inside** the container, for example

```text
postgresql://wiki:PASSWORD@db.example.org:5432/wiki?sslmode=verify-full&sslrootcert=/etc/wiki-pp/postgres/ca.crt&application_name=wiki-pp
```

The file replaces the public roots for PostgreSQL alone. It can hold several
CA certificates. Supply the CA bundle from your provider, never a private key.
With `sslrootcert` alone the wiki requires verified TLS. Combining it with
`prefer` or `disable`, repeating either option, or loading an empty, unreadable
or invalid bundle stops startup. Client certificates are not supported.
For the server identity checks see [PostgreSQL SSL support](https://www.postgresql.org/docs/current/libpq-ssl.html).

### Enable and verify

1.  Check the endpoint, database name and credentials on a test instance.
    A server that already offered TLS with a private certificate may now need
    `sslrootcert`. Check the certificate name, its dates and the CA chain if
    the handshake fails. Keep verification enabled.
2.  Configure the secret, restart one instance and check `/health`. Keep a
    protected copy of the previous configuration. Changing this option on the
    same database requires no data transfer.
3.  With the example's `application_name`, run this query as the wiki role or
    the database administrator. Open a page first. Expect at least one wiki
    session and `ssl = true` for every row.

```sql
SELECT a.pid, s.ssl, s.version, s.cipher
FROM pg_stat_activity AS a
JOIN pg_stat_ssl AS s ON s.pid = a.pid
WHERE a.datname = current_database() AND a.application_name = 'wiki-pp';
```

4.  For CA rotation, mount a bundle with the old and new CA, restart and
    verify. Rotate the database certificate, reconnect and check again before
    removing the old CA and restarting. If verification fails, restore the
    previous matching certificate and settings. Do not bypass validation.

The supplied Compose stack uses a local PostgreSQL service and a backup
container for that service. For an external database, override the wiki
service in a private `deploy/compose.override.yaml` next to `compose.yml`.
Put the complete URL in `WIKI_DATABASE_URL` in the protected `.env` file.
Omit the volume for a public CA.

```yaml
services:
  wiki:
    environment:
      DATABASE_URL: ${WIKI_DATABASE_URL:?Set the external PostgreSQL URL}
    volumes:
      - /srv/wiki/postgres-ca.crt:/etc/wiki-pp/postgres/ca.crt:ro
```

Keep the existing Compose variables. This override changes only the wiki's
connection. It does not copy existing data or redirect the bundled backup
service. Arrange and verify backups of the **external** database separately
before switching. For Kubernetes, see [Mount a PostgreSQL CA](kubernetes.md#mount-a-postgresql-ca).

## Sign-in and monitoring

Set the [Hodor](https://ortisun.github.io/hodor/) [tenant and client](sign-in.md#hodor) in the wiki environment. For a directory or enterprise identity provider, follow the [SAML 2.0 and LDAP instructions](sign-in.md#saml-20-and-ldap). Keep connector secrets on the [Hodor](https://ortisun.github.io/hodor/) host.

To export [logs, metrics and traces](telemetry.md), set `OTEL_EXPORTER_OTLP_ENDPOINT` to your collector's OTLP HTTP base URL. Apply environment changes with `docker compose up -d wiki`. Check the service at `/health` and look for its trace in the collector's destination.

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

A character of the password that is not a letter or a digit is written as in an address: `@` is `%40`, `:` is `%3A`. When a message fails, **Upkeep** shows the owner why.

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
    docker compose exec wiki wiki-pp --files-to-storage
    ```

From then on the wiki reads the bucket and gives each file to the browser. The bucket stays private, and nobody gets an address of it.

**The copy of the database no longer has the files.** Turn on the versions of the bucket, or copy it to another place, as you copy `deploy/backups`. The wiki never deletes from the bucket, because an old version may read any file. If you take the settings away, the files that went to the bucket cannot be read until you put them back.

## Keep a mirror in git

With a folder named in `.env`, each published change becomes a commit of git in that folder, by its author and on its day. The folder is in the volume of the wiki, since the rest of the disk is closed to writing:

```bash
WIKI_MIRROR=/data/mirror
WIKI_MIRROR_PUSH=1        # optional: also push to the remote `origin` that you give that folder
```

Then `docker compose up -d wiki`. The mirror is a copy: the database stays the source, and the backup is still the copy to keep. When the mirror fails, **Upkeep** tells the owner why.

Each document is a file at its path. One file has another name: a document whose path is also a folder, such as `a.md` in a wiki that holds `a.md/b.md`, is the file `.a.md` beside the folder `a.md`, for as long as a document is under that folder.

## Update

**From 0.2.0 to 0.3.0**, the database stays at schema version 19. No migration
or data transfer is required. Keep a verified backup, the previous image and
its configuration. Test the new connection on a copy before the rollout.

- For a remote database, set [verified TLS](#postgresql-over-tls) explicitly.
  The default now tries TLS first. If the endpoint presents a certificate from
  a private authority, supply its CA bundle before upgrading.
- Start one 0.3.0 instance. Verify `/health`, the [database sessions](#enable-and-verify)
  and the 19 ledger entries before reopening traffic.
- If the new instance cannot connect, check the host name, certificate and
  mounted CA. The 0.2.0 server cannot use PostgreSQL TLS. Roll back to the
  previous image and matching settings only if the prior connection still
  meets your security requirements. Keep TLS mandatory where required.

**From 0.1.0**, expect the ledger to advance from version 17 to 19 as described
below. Keep PostgreSQL at its current major version during the application update.
For Compose, fetch the tags, select `v0.3.0` in a clean checkout and keep the
existing project name, environment, volumes and backup directory.

### Choose the version and rehearse

The operator records the old and target release commits, image digests, schema
versions, backup locations, maintenance window and person who can stop the update.
Allow time for a full restore. Keep the web files and server from the same build.
The standalone chart++ team service has a separate database and upgrade plan.
The wiki uses the [pinned chart++ executable](#chart-compatibility) for stories.

PostgreSQL upgrades automatically on startup. The server locks the migration
transaction, checks for a continuous sequence starting at 1 and applies every
missing version in order. The current target is **19**. A new installation runs
1 through 19. Check the intervening release notes before upgrading an older
database. Never edit a published migration or advance the ledger by hand.

| Starting version | Pending change | Check after startup |
|---|---|---|
| 17 | 18 creates `author_rooms`, `room_members`, `room_messages` and indexes. Then 19 runs | Existing pages, revisions, proposals and permissions remain. No private chat or session is imported |
| 18 | 19 adds nullable `provider`, `prior_text` and `applied_by` to messages | Existing drafts and messages remain readable |
| 19 | No new SQL | Restart leaves the same 19 rows |
| Gaps or a newer schema | Startup stops | Check the image and database identity. Investigate the mismatch before retrying |

Restore a current backup into a **new**, isolated PostgreSQL database. For example,
with a private service profile pointing at the rehearsal server and an empty
database called `wiki_restore`, run the following from `deploy/`.

```bash
PGSERVICE=wiki_rehearsal pg_restore --exit-on-error --single-transaction \
  --no-owner --no-privileges -d wiki_restore "backups/$DUMP"
```

Use the intended application role as the restore owner. Configure an isolated
instance with that database, a private volume, test credentials and no outgoing
email, mirror pushes or assistant requests. Do not connect it to a writable
production bucket. Run the checks below, restart and repeat. Record upgrade and
restore durations. Postpone the change if recovery does not fit the window.

### Apply the update

1.  Prepare the target image before stopping traffic. From the target checkout's
    `deploy/`, run `docker compose build wiki` or use the approved image. Keep
    the old image by digest. Verify the database address and schema privileges.
2.  Ask editors to finish syncing their changes. Close external traffic, including
    agent writes and WebSockets. Stop every old wiki process. Keep PostgreSQL up.
    Record the counts below and a known page, closed folder and pending proposal.
3.  Run the backup from the installed deployment. Check for a newly completed
    dump. An empty wiki can skip the copy. Preserve it off the host with the
    matching volume, secrets, installation master key and bucket version if used.
    Verify a restore before proceeding.

```bash
docker compose stop wiki
docker compose run --rm backup once
```

4.  Start one target instance with the same Compose project, database and
    volume. Keep traffic closed. For Kubernetes use the same checks with the
    [Helm upgrade](kubernetes.md). Do not mix server versions during migration.

```bash
docker compose up -d --no-deps wiki
docker compose ps wiki
docker compose logs --tail=50 wiki
```

Read logs privately. Run the following with
`docker compose exec postgres psql -U wiki -d wiki` before and after the change.
Run the last two queries only after version 19. Expect versions 1 through 19,
unchanged original counts and a successful column check.

```sql
SELECT version FROM migrations ORDER BY version;
SELECT COUNT(*) FROM documents;
SELECT COUNT(*) FROM revisions;
SELECT COUNT(*) FROM changes;
SELECT COUNT(*) FROM principals;
SELECT COUNT(*) FROM author_rooms;
SELECT provider, prior_text, applied_by FROM room_messages LIMIT 0;
```

5.  Check that `/health` returns 200. Open the recorded page and proposal.
    Verify that a reader still cannot open the closed folder. On the rehearsal
    copy test two editors, reconnect, reload a draft and play a chart. Check
    [pointer routing](shared-authoring.md#operation-and-limits).
    Reopen traffic only after the checks pass. Watch errors, database locks,
    WebSocket reconnects and failed saves.

### Recover a failed update

If SQL fails, PostgreSQL rolls back the transaction. Stop the failing instance,
keep traffic closed, review the logs and check permissions, available space and
locks before retrying. The migration transaction has no statement timeout.
Use the agreed abort time and allow rollback to finish.

After a committed migration, reverting an image or a Helm revision leaves the
database at the new version. Before writes resume, restore the pre-update dump
into a fresh database, restore matching files and configuration, and point the
previous image there. Verify the old ledger, data and access checks before routing
traffic. Keep the failed database for diagnosis. If writes resumed, freeze and
back up the latest state first. Prefer a corrective migration. Reconcile new
edits on a copy and obtain the owner's decision on any data loss before switching.

For the next release, append a migration in `crates/server/src/migrations.rs`
and extend the [published fixture](server-in-rust.md). Start with additive
changes, backfill in resumable batches and retire old fields in a later release.
Record the upgrade path, lock and restore timings and verification queries.
Test the previous schema, repeated startup and failure recovery with
`TEST_DATABASE_URL="$(tools/test-db.sh)" cargo test -p wiki-pp-server --test migrations`
from the repository root against a disposable test cluster.

### From an installation of before 2026-12-25

Until that day the image held a server written in Node. Follow the migration steps above, and what the installation keeps is the same: the database, the volume of the wiki, `.env`, the names of the services, and the number of the user that owns the volume, 1000. What changes:

*   **The build compiles the server,** which takes more memory and more time than the image of before: [build somewhere else](#build-somewhere-else) on a server with 2 GiB.
*   **`docker compose exec wiki node apps/server/src/main.ts ...` no longer exists.** The program is `wiki-pp`: `docker compose exec wiki wiki-pp --new-owner-address`.
*   **HTTP and mail use public roots.** The [PostgreSQL CA setting](#postgresql-over-tls) applies only to the database. The server trusts the certificates of Mozilla that are compiled into it, and reads no `NODE_EXTRA_CA_CERTS`: an identity provider, a model, a bucket or an email server with such a certificate is not reached over TLS.
*   **`SMTP_URL` takes fewer options:** `requireTLS`, `ignoreTLS`, `name`, `servername`, `authMethod` and `tls.rejectUnauthorized`. With another one every message fails, and **Upkeep** names the options that are known, to the owner.
*   **To go back,** restore the copy of the database of before the update and build the commit of before it. The old image predates migrations 15 through 19.

[What changed from the Node server](server-in-rust.md#what-changed-from-the-node-server) has the whole list.

## When something goes wrong

| What happens | What to do |
|---|---|
| The browser says that the certificate is not valid | `docker compose logs proxy`. Usually a name does not point to the server yet, or the port 80 is closed |
| The wiki does not answer | `docker compose ps` and `docker compose logs wiki`. `https://wiki.example.com/health` answers `ok` when the wiki and its database work |
| `password authentication failed` in the log | PostgreSQL keeps the password of its first start. Put that one back in `.env` |
| A picture does not open, and the wiki says `The storage of files … answered 403` | The key does not read the bucket, or `FILES_REGION` is not the region of the bucket. The message carries what the service answered |
| The wiki says `The storage of files … does not have this file any more` | The object was deleted in the bucket. Put it back from the copy of the bucket, under the same name |
| Live pointers keep connecting | Allow WebSocket upgrades on `/api/live/read/{revision}/pointers`, `/api/live/edit/{revision}/pointers` and `/api/rooms/{id}/pointers`. Forward the original host and origin. Check that both people have the same version and view open. [Try it with two accounts](shared-authoring.md#read-or-edit-together) |
| Two people edit the same page and do not see each other | The connection that carries the text (`/api/together`, a WebSocket) does not pass. The Caddy of this folder carries it. Another proxy, or a firewall in front, has to let the `Upgrade` header through. Each person still writes and saves, and the wiki joins the versions |
| **Upkeep** says `The email was not sent` | The reason follows it, for the owner. Usually the user or the password of `SMTP_URL`, or a sender in `MAIL_FROM` that the provider does not accept |
| An export, or the first copy of a mirror, fails on a very large wiki, and the log says `The database cut a statement that passed its limit of time` | One statement took more than 30 seconds. Write a longer limit in `.env`, such as `STATEMENT_TIMEOUT_SECONDS=300`, and `docker compose up -d wiki`. `0` is no limit |
| You lost your password, or the phone with your second factor | `docker compose exec wiki wiki-pp --new-owner-address` writes a new address for the owner. It forgets the password and turns the second factor off |
| `docker compose up` says that the wiki is `unhealthy` | The wiki did not answer `/health`, which asks the database. `docker compose logs wiki` says why in one sentence |

## Build somewhere else

The build compiles two programs from their source, the command line of chart++ and the server of the wiki, and that asks for more memory than the wiki does when it runs. With 2 processors and 2 GiB the build of the server passed at the edge of the memory, with nothing else running ([the image](server-in-rust.md#the-image)), and a server also runs PostgreSQL, Caddy and draw.io. On a small server, build on your machine and send the result. Say the kind of processor of the server:

```bash
docker compose build wiki
docker save wiki-pp | gzip | ssh server 'gunzip | docker load'
ssh server 'cd wiki-pp/deploy && docker compose up -d --no-build'
```

When the two processors are not the same, put `DOCKER_DEFAULT_PLATFORM=linux/amd64` before the first command. It takes much longer.

`LONELY_CHART_SOURCE` in `.env` names another source of chart++: a folder, or an address of git with a branch or a tag.

## Chart compatibility

The editor in wiki++ 0.3.0 uses [chart++ 0.2.0](https://github.com/ortisun/chart-pp/commit/58e53d4379850df780136575fb66a80932bce818). Compose pins that revision as a build context. Build the wiki image from this release with `docker compose build wiki` in `deploy/` and follow the [upgrade plan](#update). If you set `LONELY_CHART_SOURCE`, update its checkout too. The 0.1.0 binaries predate the new presets.

For a native installation, check out that revision in chart++, run `cargo build --locked --release --bin chart-pp` there and point `LONELY_CHART_BIN` at the resulting executable. Restart wiki++ and play **Insert chart++ example** in a test page. An installation without the executable still saves the text and reports that playback is unavailable. Changing the compiler alone requires no database migration or new permission.

When upgrading the catalog, pin the new chart++ commit in Compose and the Kubernetes build instructions. From wiki++ run `python3 tools/chart-catalog.py ../chart-pp` against that clean checkout, then `LONELY_CHART_BIN=../chart-pp/target/release/chart-pp pnpm check`. The generator copies names, tags, stencil outlines and MIT-licensed preview equations. The player renders vendor marks locally. The editor loads its index only for stories.
