# Build editions are compile-time, schema-identical and data-preserving

Ticketry ships two products from one source tree: Pocock and Core. Core adds the capabilities listed in `config/editions.json`, such as Plan and sprint planning. Each binary is compiled as exactly one **Build edition**, chosen by `TICKETRY_EDITION` when it is built. Pocock is the default when the variable is unset, signed releases included; `core` is the only alternative, and any other value fails before native libghostty preparation, Cargo, Tauri or Vite starts. Changing the edition means rebuilding.

We chose a compile-time constant over a runtime switch because a runtime switch is what we already retired. [ADR 0004](0004-projects-behind-an-installation-feature-flag.md) and [ADR 0005](0005-the-sidebar-is-an-installation-gated-surface.md) gated surfaces behind Installation feature flags in `features.json`. CODING-1230 removed those flags, together with profiles and recent-project lists, because every reader of a runtime gate is a place where the application can be in two shapes at once. An edition fixed at build time has one shape per binary. Tests, e2e runs and release builds name the edition they target, and a gate can't change underneath a running session.

## What an edition may and may not change

- **Compile-time only.** In Rust, the `ticketry-edition` crate alone declares and reads the `edition-core` Cargo feature. The root package and `ticketry-dev-tools` only forward it there, and every other crate asks `ticketry_edition::has`. In the frontend, `src/shared/config/edition.ts` alone reads the `__TICKETRY_EDITION__` define, and everything else asks `editionHas`. No shipping code reads an edition from `import.meta.env`, URL parameters, browser storage or settings. The host's reported edition is informational only.
- **Schema-identical.** Both editions publish the same GraphQL SDL and run the same migration chain against the same final schema. The generated contract carries no edition concept. An edition hides or omits surfaces and actions; it never adds or removes a table, column, field or mutation.
- **Data-preserving.** A database written by one edition opens unchanged in the other. Work created through a Core-only surface, such as sprints, stays in the database under Pocock and is simply not offered.
- **One switch.** The edition replaces the Roadmap availability switch (`TICKETRY_ROADMAP_ENABLED`, `__TICKETRY_ROADMAP_ENABLED__`, `ROADMAP_ENABLED`). Those names are retired and must not return beside it.

## Consequences

- Trying Core means running or installing a Core build, for example `TICKETRY_EDITION=core bun run web`. No setting turns it on.
- Every launcher and `release:build` logs `Edition: <edition> (default|explicit)` once, so a log shows which product produced it.
- Guards keep the decision from eroding: `studio/src/test/profileAndFeatureRemoval.test.ts` covers the frontend define, runtime edition reads, retired Roadmap names in shipping code, scripts and configs, and the generated SDL. `studio/src-tauri/tests/edition_feature_guard.rs` covers which manifests and crates may name `edition-core`.
