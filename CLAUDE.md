# Agent guidance — unified Studio application

**Read this before changing anything in this repository.** The repository
contains the complete Ticketry application: its Rust services, Tauri shell,
GraphQL and MCP contracts, and one frontend. The canonical frontend entry is
`studio/index.html` → `studio/src/main.tsx`; its Vite development server listens
on `127.0.0.1:5174`. Work-item planning, agent lifecycle, terminals,
worktrees, documents, prompts, modals, and launch flows belong to this
application.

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

Use the application's canonical runtime scripts. `bun run desktop:dev` and
`bun run dev` rebuild and launch the desktop application. `bun run web` starts the
frontend with the supporting Rust GraphQL adapter.

Embedded native libghostty is the terminal renderer on supported macOS desktop
builds, development and packaged alike (CODING-1486). Ordinary desktop and
release commands prepare and link the pinned library; no URL parameter, stored
setting, or build flag is needed. Browser development renders with xterm over
the `browserTerminalClient` WebSocket adapter to the Rust terminal adapter, and
xterm is the compatibility fallback everywhere. CODING-1487 removed the
`ghostty-wasm` renderer; its snapshot and recovery steps are in
[`docs/archive/ghostty-wasm-restore.md`](docs/archive/ghostty-wasm-restore.md).

## Code structure — governing rules

The file tree is the primary map of this project. Someone should be able to
understand what the app does by reading folder and file names alone, before
opening any code. To keep that true:

- **Small, focused files.** One concern per module. When a file grows past
  roughly 300–400 lines, split it by concern instead of adding to it. Never
  bolt a new responsibility onto an existing file because it is convenient.
- **Frontend layout** (`studio/src/`): `app/` holds the shell (navigation,
  modals, onboarding, startup, styles); `features/<domain>/` holds one folder
  per domain with its own `api`/`queries`/`mutations`/`selectors`/`internal`
  split; `shared/` holds cross-feature plumbing only; `runtime/` holds the
  browser-vs-desktop contract and implementations; `state/` stays minimal.
  New UI code goes in the feature folder it belongs to — create a new
  `features/<domain>/` folder rather than growing `shared/` or `app/`.
- **Rust service layout** (`studio/src-tauri/src/`): keep each capability in a
  focused module. Database-backed GraphQL starts with migrations, SeaORM
  entities, and Seaography registration. Native host commands stay narrow.
  Workspace crates live under `studio/src-tauri/crates/<tier>/<crate>/` in
  dependency order: `foundation`, `config`, `worktracking`, `execution`,
  `surfaces`, then `app`. Crates may depend within their tier or on a lower
  tier, never on a higher tier.
  Each Rust crate exposes its external contract only from `src/lib.rs`.
  Implementation modules use private `mod` declarations, crate-internal seams
  use `pub(crate)`, and `lib.rs` re-exports each approved public item. Do not
  make nested module paths part of a crate's API. Keep the public API boundary
  contract test equal to every deliberate export.
- **Name by purpose.** File and folder names must say what the code does
  (`ranking.rs`, `desktopRuntime.ts`), not generic buckets (`utils2.ts`,
  `helpers.rs`, `misc/`).
- **Refactor opportunistically.** When touching an oversized file, prefer extracting the piece
  you're changing into its own module over enlarging the file.

## Database-backed GraphQL Models — governing rules

Ticketry's Rust GraphQL surface is migration-first and generated-contract-first:

- **Begin with generated CRUD.** Seaography-generated model CRUD, filters,
  ordering, pagination, inputs, and outputs are the default capability. Author
  caller-specific `.graphql` operations and review the generated SDL as public
  API. Never patch generated entities, SDL, or bindings by hand.
- **Restrict writes at the public boundary.** An identity-scoped update or
  delete binds a non-null identity into its filter. Its input allowlists only
  caller-writable fields and preserves `omitted | null | value`; it never
  exposes project ownership, derived module ancestry, ranks, revisions,
  timestamps, counters, or other protected fields.
- **Use one model-shaped write seam.** If a raw generated mutator would bypass
  Ticketry invariants, keep it private and expose one restricted authored
  create/update/delete operation for that Model. The operation remains CRUD;
  it delegates to internal model operations for validation, locking, revision
  allocation, derived-field repair, pruning, cascades, and event planning.
- **Do not turn helpers into APIs.** WorkItem parent, blockers,
  classification, archive, and state are fields or relationships on the one
  WorkItem update contract. Reparenting, blocker-cycle validation, transitions,
  and archive cascades may require focused internal modules, but do not justify
  separate public mutations. A state transition supplied through WorkItem
  update remains an exclusive patch and cannot be mixed with unrelated fields.
- **Quarantine genuine exceptions.** Only behavior that cannot be expressed as
  model CRUD may be a named domain operation. Record every exception and its
  reason in the route/operation registry; keep that registry exactly equal to
  the live GraphQL mutation surface. The current exceptions are work-item
  reorder, module-presentation reorder, sprint reorder, sprint-goal reorder, state reorder, issue-type reorder,
  remove-state-from-workflow, Board leave and removal, and onboarding acknowledgement.
- **Require evidence for deviations.** Stop before adding replacement CRUD,
  per-field/per-relationship RPCs, a DAO or repository that mirrors SeaORM,
  mirrored DTOs, `mutation: false`, or generated-file patches. Record the exact
  missing behavior, why database/framework facilities cannot provide it, the
  smallest custom seam, and a test preventing the deviation from spreading.
- **Converge client state deliberately.** Updates return the authoritative
  changed entity. When membership or ordering can change, update or refetch all
  affected lists; creates update/refetch lists and deletes evict known
  identities or explicitly refetch.
- **Keep one frontend state owner.** Apollo's `InMemoryCache` owns server data
  and client-only state. Selector or persistence adapters may write cache rows,
  but they must not retain a second application-state snapshot.

## Reference

| Doc | Purpose |
| --- | --- |
| [`README.md`](README.md) | Application layout and install/run/validate commands. |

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

## Runtime validation

Embedded native libghostty is the terminal renderer in development desktop and
packaged desktop builds. It runs Ticketry's validated tmux attach command inside
its own PTY and draws in a native view inside the Ticketry window, so terminal
output never enters the WebView. Lifecycle, layout, visibility and focus control
messages still travel over IPC — "no output IPC" does not mean "no IPC".
Browser development renders with xterm over the `browserTerminalClient`
WebSocket adapter to the Rust terminal adapter. xterm is also the compatibility
fallback everywhere, including when native rendering is unavailable or fails.
tmux owns durable terminal sessions under every renderer.

Each build compiles exactly one edition, chosen at build time by
`TICKETRY_EDITION`: `pocock` is the default when unset (signed releases
included) and `core` is the only alternative; any other value fails before
native libghostty preparation, Cargo, Tauri, or Vite starts. Core enables the
Rust `edition-core` Cargo feature and adds the capabilities in
`config/editions.json`, such as Plan and sprint planning. Every launcher and
`release:build` logs `Edition: <edition> (default|explicit)` once. Example:
`TICKETRY_EDITION=core bun run web`.

Install from the repository root, then run:

```bash
bun run typecheck
bun run --cwd studio test
bun run --cwd studio build
```

Keep the runtime facts here and in [`AGENTS.md`](AGENTS.md) consistent.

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
