# Ticketry desktop application

Keep user-facing responses very concise. Lead with the direct answer or blocker;
add detail only when the user asks for it.

This repository owns the complete Ticketry desktop application: the React
frontend, Tauri shell, in-process Rust services, MCP listener, and generated
GraphQL contracts required by that application.

## Build routing on enrolled Macs

On macOS with `~/.config/ticketry-cloud/config.json`, use
`~/.local/bin/ticketry-cloud build . both` for portable frontend and Rust
builds. Use `rust-test`, `test`, `typecheck`, `acceptance`, `graphql`, `e2e`
or `check` instead of `build` for those checks. Choose `core` or `pocock` for
one edition. Use the current worktree and review and stage new files first.
Never push a branch solely to run checks. Report Cloud failures without
automatically retrying locally. See [Cloud builds](scripts/codex-cloud/README.md).

Keep focused unit tests, development servers, desktop, native Ghostty, signing
and packaging local. Use `TICKETRY_LOCAL=1` for explicitly requested local
runs. In Linux Cloud, CI and unenrolled checkouts run repo commands directly.

## Feature verification

Before changing or verifying a feature, read the
[feature map](docs/feature-map/README.md) for its entry points, surfaces,
verification paths and known coverage gaps. Update the map in the same change
that alters behavior.

Each mapped feature has a browser suite at
`studio/e2e/features/<feature-id>.spec.ts`. Run
`bun run --cwd studio test:e2e:feature <feature-id>` for the feature being built
or changed, and `bun run --cwd studio test:e2e:features` for the full app. Keep
the entry and its suite aligned; the drift check
(`bun run --cwd studio test:e2e:features --check`) enforces that alignment.
Each entry declares `Editions:`. Feature runs build the default Pocock edition
and skip core-only features and `@edition-core` cases; prefix
`TICKETRY_EDITION=core` to run the core edition.

Use `bun run desktop:dev` or `bun run dev` from the repository root for local
desktop development. Both commands rebuild and launch Ticketry. Keep browser-
only service commands as supporting development tools, not as a separate product.

Code structure is a governing constraint, not a preference: keep files small
and single-purpose, place frontend code in `studio/src/features/<domain>/`
(with `app/` for the shell and `shared/` for cross-feature plumbing only), and
give each Rust backend capability its own focused module under
`studio/src-tauri/src/`, with database-backed GraphQL composed through
SeaORM and Seaography.
Workspace crates live under `studio/src-tauri/crates/<tier>/<crate>/` in
dependency order: `foundation`, `config`, `worktracking`, `execution`,
`surfaces`, then `app`. Crates may depend within their tier or on a lower tier,
never on a higher tier.
Each Rust crate exposes its external contract only from `src/lib.rs`:
implementation modules are private, crate-internal seams use `pub(crate)`, and
the crate root explicitly re-exports approved public items. Do not expose
nested module paths. Update the public API boundary contract test for every
deliberate export.
When a file outgrows one concern, split it rather than extend it. The full
rules live in [`CLAUDE.md`](CLAUDE.md) under "Code structure — governing
rules"; keep the two documents consistent.

Database-backed GraphQL Models are migration-first and generated-contract-first.
Start with generated Seaography CRUD and caller-specific GraphQL operations.
Each public write must bind a concrete identity and allowlist only the fields
that the caller may change. If unrestricted generated CRUD would expose protected
fields or bypass a Ticketry invariant, keep that mutator private and expose one
restricted, model-shaped create/update/delete seam instead. Keep validation,
locking, revisions, derived-field repair, cascades, and event planning behind
that seam.

Do not replace model CRUD with per-field or per-relationship RPCs. In
particular, WorkItem parent, blocker, classification, archive, and state requests
enter through the restricted WorkItem update contract; hierarchy, dependency,
transition, and revision code remains internal and transactional. Only behavior
that cannot be represented as model CRUD may become a named domain operation,
and it must be recorded in the route/operation registry with the reason. The
current exceptions are work-item reorder, module-presentation reorder, sprint reorder, sprint-goal reorder, state
reorder, issue-type reorder, remove-state-from-workflow, Board leave and removal, and onboarding
acknowledgement. Do not add
replacement CRUD, DAO/repository layers that mirror SeaORM, mirrored DTOs,
`mutation: false`, or generated-file patches without a written exception that
identifies the missing behavior, rejected framework/database facilities, the
smallest custom seam, and its drift-prevention test.

The MCP listener binds `<data-directory>/mcp.sock` under the data-directory
ownership guard. Provider MCP uses the packaged `ticketry-hook mcp` stdio bridge;
there is no MCP TCP port or port override.

First-run onboarding offers global MCP setup (checked by default). Once the
user accepts, installed, packaged Ticketry registers a user-level global
`ticketry` stdio server for Claude Code and Codex against the product data
directory, then repairs it on each start. A skipped or undecided setup writes
neither provider file (CODING-2892); adding it later from Settings is
CODING-2893. Plain CLI sessions can read and update work across all projects,
manage dependencies, and launch work from any folder. Workflow gates
and agent-allowed transition permissions still apply; `terminate_current_run`
and other run-only controls are refused. Ticketry-launched agents use their
credentialed, run-scoped `ticketry` server instead, preserving project scope
and run controls. Run mode never falls back to global authority.

Development builds, the GraphQL development adapter, and launches with
`TICKETRY_DATA_DIR`, `TICKETRY_PRODUCT_DATA_DIR`, `MUXED_DATA_DIR`, or
`TICKETRY_DATA_DIR_NAME` set never register globally. To register by hand, add
a user-level stdio server named `ticketry` with the absolute packaged hook path
and arguments matching `ticketry-hook mcp --data-dir <absolute-data-directory>
--global`. This command runs the bridge; it does not edit provider configuration.
Global mode requires no authorization secret and cannot be combined with
`--agent-run-id`. Registration persists on quit: offline calls return
`service_unavailable` while CLI sessions keep running. Restart Ticketry and
reconnect through the CLI's MCP controls (Claude `/mcp`) to restore access.
See [`docs/plans/CODING-2533-global-mcp-spec.md`](docs/plans/CODING-2533-global-mcp-spec.md).

Ticketry has no product REST API. Browser development may use the Rust GraphQL
adapter, but it must not grow into a second backend or external compatibility
contract.

Apollo's `InMemoryCache` is the frontend's one state owner for server records
and client-only state. Selector and persistence adapters may write cache rows,
but must not retain a second application-state snapshot.

Keep the Tauri/webview boundary narrow. Embedded native libghostty is the
terminal renderer in development desktop and packaged desktop builds. It runs
the validated tmux attach command in its own PTY and draws in a native view
inside the Ticketry window, so terminal output stays out of the webview;
lifecycle, layout, visibility and focus control messages still use IPC. It links
from the shipping Cargo package's default features, and `bun run --cwd studio
libghostty:prepare` stages the pinned static
library that every desktop and release build needs. Browser development renders
with xterm over the `browserTerminalClient` WebSocket adapter to the Rust
terminal adapter. xterm is also the compatibility fallback everywhere, including
when native rendering is unavailable or fails. CODING-1487 removed the
`ghostty-wasm` renderer, its prepare hooks, and its selectable override; the
snapshot and recovery steps are in `docs/archive/ghostty-wasm-restore.md`. tmux
remains responsible for durable sessions, and a renderer change must not change
a run, tmux session identity, or persisted terminal record.

Each build compiles exactly one edition, chosen at build time by
`TICKETRY_EDITION`: `pocock` is the default when unset (signed releases
included) and `core` is the only alternative; any other value fails before
native libghostty preparation, Cargo, Tauri, or Vite starts. Core enables the
Rust `edition-core` Cargo feature and adds the capabilities in
`config/editions.json`, such as Plan and sprint planning. Every launcher and
`release:build` logs `Edition: <edition> (default|explicit)` once. Example:
`TICKETRY_EDITION=core bun run web`.

Development data must remain isolated from live application data. Generated
databases, caches, native libraries, and build output must not be
committed.

Development frontend, Rust runtime, and MCP output is persisted at
`.ticketry-dev/logs/ticketry.log`. Use `bun run logs` to inspect recent output,
`bun run logs:follow` while reproducing a problem, and `bun run logs:clear` to
start a clean capture. This directory is generated and must not be committed.

Every user-visible Studio UI behavior change must add or update an automated
acceptance case in `studio/src/test/*Acceptance.test.tsx`. Keep the numbered
overhaul gate current and run `bun run --cwd studio test:overhaul` before handing the change off.

## Rust builds and disk use

- **There is one set of build settings.** `[profile.dev]` in
  `studio/src-tauri/Cargo.toml` already limits debug information. A build with
  `CARGO_PROFILE_*`, `CARGO_INCREMENTAL` or `RUSTFLAGS` set fails, because each
  combination makes Cargo keep another full copy of the workspace; the check is
  `ticketry-shared-features/build.rs`. Only CI may set `CARGO_INCREMENTAL=0`.
- **Keep one third-party feature set.** `ticketry-shared-features` asks for the
  features the application uses, so `cargo test -p <crate>` reuses its builds.
  After changing a dependency or adding a crate, run `bun run features:sync`
  (needs `cargo install cargo-hakari --locked`) and read its diff: hakari also
  copies features only tests ask for, and the application would ship them. Put
  those crates under `final-excludes` in `studio/src-tauri/.config/hakari.toml`.
  `ticketry-hook` stays outside. Do not turn on extra features of shipped
  third-party crates for tests, such as tokio's `test-util`;
  `tests/shared_build_settings.rs` fails when tests need a second copy.
- **Free disk with `bun run target:prune`.** It deletes intermediate build
  output once `target/` passes 20 GB (`--limit-gb N` or `--force` to override),
  keeps built binaries and app bundles, and refuses while a build, a test run or
  a program from `target/` is running. `bun run target:size` only reports.
- **Add root integration tests to a shared binary.** Every test target links the
  whole application, so `studio/src-tauri/tests/*.rs` files are modules of
  `tests/it/main.rs`, or of `tests/terminal/main.rs` when they hold the tmux
  environment lock. Run one file with `cargo test --test it <file>::`. Only a
  test that needs its own process gets a `[[test]]` in `Cargo.toml`;
  `tests/test_target_layout.rs` enforces this. Crates do the same in Cargo's own
  layout: tests go in the crate's `tests/it/`, listed in its `main.rs`.

## Feature-map maintenance

When building or changing a feature, update its feature-map entry and its
corresponding end-to-end suite in the same change. Run
`bun run e2e:verify [--feature <area-id>]` from the repository root to sweep the
running app and repair drift. Omit `--feature` for the whole-app sweep; pass
`--feature <area-id>` to limit the sweep to that feature area.

## LLD authoring

Use the repository's [lld-html-authoring skill](.agents/skills/lld-html-authoring/SKILL.md)
for all new or revised standalone HTML LLDs. Start from its
[dark template](.agents/skills/lld-html-authoring/assets/lld-template.html).
Keep the compact file-change browser, search, action filters, file inspector,
keyboard navigation, and deep links. Dark mode is the default for every LLD,
including on systems that prefer light mode; set it before the first paint.

Author `LLD.html` directly unless the task explicitly requires Markdown as the
source of truth. For a required Markdown LLD, provide a matching dark HTML
review artifact using the same layout, with authority labeled accurately.
Use Ticketry's supplied design directory exactly and keep supporting assets
inside it. Run the skill's HTML and applicable Ticketry location checks and
inspect both desktop and narrow layouts before handing off.

<!-- reuse-rule:start -->
## Reuse before writing code

Start with the [capability guide](docs/guides/how-to-add-a-capability.md):
it maps common tasks to the supported module, generator and closest example.

**Before coding**, every feature plan answers these questions, linking an
existing example for each answer:

1. Which existing module or framework can do this?
2. What can be configuration or generated code?
3. What genuinely new behavior must we implement?

**At review**, ask:

1. Is this responsibility already owned by a framework or shared module?
2. Is the custom code justified?
3. Does the next similar feature become cheaper to author?

A second similar implementation starts a reuse discussion, not a mandatory
abstraction. The scanner finds repeated syntax, not repeated responsibility, so
a clean `bun run reuse:check` does not answer the review questions. There are no
lines-of-code quotas. A rule blocks only when the violation is objectively
detectable and a Supported-now replacement exists.
<!-- reuse-rule:end -->
