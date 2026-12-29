# Changelog

## [Unreleased]

## [0.3.0] - 2026-12-29

### Added

- Connect wiki++ to PostgreSQL over TLS. Set `sslmode=verify-full` in
  `DATABASE_URL` to require encryption and verify the certificate chain and
  server name. In wiki++, `sslmode=require` performs the same checks.
- Trust a private database CA with `sslrootcert`. The Helm chart can mount a
  PEM bundle from a Secret using `databaseCaSecret`.

### Upgrade from 0.2.0

The database stays at schema version 19. No new migration is required. The
default `prefer` tries TLS first and permits plaintext if the server declines
TLS. An invalid certificate fails the connection. Configure the CA bundle
before upgrading a database that uses a private certificate.

For production, require verified TLS and check the wiki sessions in
`pg_stat_ssl` after restarting. The 0.2.0 server cannot use PostgreSQL TLS.
The chart++ compiler stays at 0.2.0.

Read the [TLS guide](https://github.com/ortisun/wiki-pp/blob/v0.3.0/docs/online.md#postgresql-over-tls),
[upgrade and recovery plan](https://github.com/ortisun/wiki-pp/blob/v0.3.0/docs/online.md#update)
and [Kubernetes instructions](https://github.com/ortisun/wiki-pp/blob/v0.3.0/docs/kubernetes.md#mount-a-postgresql-ca).
The attached Helm package requires a separately built wiki image.

## [0.2.0] - 2026-12-29

### Added

- Open a page or story to see other readers' pointers. Follow a collaborator,
  hide your pointer or work together in the editor without creating a room.
- Prepare a private draft with coauthors, discuss changes and submit the
  result for review. Existing draft links continue to work.
- Browse chart++ motion presets and asset sets when editing a story.
  This release builds against chart++ 0.2.0.

### Fixed

- Keep motion controls visible on narrow screens.
- Refuse startup if the migration history has gaps or exceeds the supported version.

### Upgrade from 0.1.0

Back up PostgreSQL and associated files, verify a restore and stop writers.
Start one 0.2.0 instance with matching web assets. It applies migrations 18
and 19 in a single transaction. Check all 19 versions, page access, saved drafts
and WebSocket routing before reopening traffic. To recover after commit,
restore matching data and the previous image. Reconcile any later edits first.

Read the [upgrade and recovery plan](https://github.com/ortisun/wiki-pp/blob/v0.2.0/docs/online.md#update)
and the [Kubernetes instructions](https://github.com/ortisun/wiki-pp/blob/v0.2.0/docs/kubernetes.md).
The attached Helm package requires a separately built wiki image.

## [0.1.0] - 2026-12-28

### Added

- Install wiki++ on Kubernetes with a Helm chart, persistent storage and optional TLS Ingress.

- Write and review versioned pages, diagrams and files. Move pages with a preview of
  link changes, track reading progress, search by prefix, browse the graph and present
  a document as slides.
- Keep personal notes by topic, pin and search them, and grant read access to selected
  accounts or all wiki readers. Notes start private. Highlights, linked study notes and
  spaced review stay separate.
- Manage access, anonymous reading, agent tools and AI chat from the administration
  area. Configure the provider and model and protect stored credentials with the
  installation's master key.
- Connect agent clients through MCP, export telemetry through OpenTelemetry and keep
  a Git mirror of published content.

### Changed

- The project is now **wiki++**. Use `wiki-pp` for the executable, container image
  and MCP plugin. Existing volumes, identity provider settings, document identifiers
  and webhook headers carry over. See the [upgrade instructions](https://github.com/ortisun/wiki-pp/blob/v0.1.0/README.md#upgrading-from-lonely-wiki).

### Fixed

- Report the installed server version during MCP initialization.
- Enforce the limit of 20 webhook addresses even when several requests arrive together.
- Respect links that open in another tab and keep move confirmations in sync with unsaved edits.

[Unreleased]: https://github.com/ortisun/wiki-pp/compare/v0.3.0...develop
[0.3.0]: https://github.com/ortisun/wiki-pp/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/ortisun/wiki-pp/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/ortisun/wiki-pp/releases/tag/v0.1.0
