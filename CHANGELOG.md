# Changelog

## [Unreleased]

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

[Unreleased]: https://github.com/ortisun/wiki-pp/compare/v0.1.0...develop
[0.1.0]: https://github.com/ortisun/wiki-pp/releases/tag/v0.1.0
