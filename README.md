# Ticketry desktop application

Ticketry is a React application hosted by a Tauri desktop shell. The desktop
process owns the SeaORM database, Seaography GraphQL schema, MCP listener,
terminal lifecycle, and native host operations directly. There is no Python
product runtime or external REST contract.

<p align="center">
  <a href="https://github.com/ticketry-hq/ticketry/releases/download/0.2.0/Ticketry_0.2.0_aarch64.dmg">
    <img src="https://img.shields.io/badge/Download_Ticketry_0.2.0-macOS_Apple_silicon-2675f5?style=for-the-badge&logo=apple&logoColor=white" alt="Download Ticketry 0.2.0 for Apple silicon Macs">
  </a>
</p>

The current build requires macOS 11 or newer on an Apple silicon Mac. Release
downloads are available to repository collaborators.

```text
studio/   React/Vite frontend, Tauri shell, Rust services, and generated GraphQL contracts
scripts/  Development, validation, and release tooling
spec/     Application design history
```

## Screenshots

![An agent reviewing a completed work item and filing its findings](screenshots/agent-review.png)

![A work item with its description, acceptance criteria, and agent controls](screenshots/work-item-details.png)

![The rich-text spec editor open inside a work item](screenshots/spec-editor.png)

## Development

Use Bun 1.4.2 for packages and scripts. Node.js 22 remains the runtime for
Node-based tooling and tests; desktop builds also require Rust.
Install dependencies, then launch the canonical desktop application:

```bash
bun install
bun run desktop:dev
# or: bun run dev
```

The launcher rebuilds the Rust application as `Ticketry Dev`, with its own app
identifier and a per-worktree development profile. It can run beside an
installed `Ticketry` app without sharing data, tmux sessions, frontend ports,
or MCP listeners. MCP binds `mcp.sock` inside the owned data directory;
providers connect through the packaged `ticketry-hook mcp` stdio bridge.
Development builds never register a global provider server, even when using
production data.
Frontend, Rust runtime, and MCP output is written to
`.ticketry-dev/logs/ticketry.log`.
Every launch is also a startup measurement: once the desktop and the frontend
finish booting, the launcher prints their startup times against the median of
the last ten launches and shouts `STARTUP TIME REGRESSION` when one is more
than 1.25x slower. `bun run logs:startup` prints the same comparison.

To run that development build as the main app against the writable production
data and product tmux sessions, close the installed app first, then run:

```bash
bun run desktop:dev:prod
```

The production data-directory lock still applies, so a second Ticketry process
will refuse to start. The command respects `TICKETRY_DATA_DIR` and
`TICKETRY_DATA_DIR_NAME`, and keeps development diagnostics in
`.ticketry-dev/logs/ticketry.log` for agent inspection.

The web launcher and Vite run on Bun; a small Rust adapter supplies GraphQL.
The production-data launcher shares
`~/.config/ticketry/state.db` and the product tmux namespace with the installed
app:

```bash
bun run web
```

Both web launchers also start the planner listener against the same in-process
GraphQL schema and stop it when the adapter exits. `TICKETRY_PLANNER_PORT` selects
a fixed loopback port; by default the OS chooses an available port. The launcher
prints the planner URL without its instance credential.

For browser development with the same per-worktree isolation as
`desktop:dev`, use:

```bash
bun run web:dev
```

Add `--log-to-file` to mirror browser console records and Rust story-move
diagnostics into `.ticketry-dev/logs/ticketry.log`:

```bash
bun run web -- --log-to-file
```

The production web launcher and installed app use the same product database
and tmux namespace. Only one may run at a time. The second process refuses to
open the data directory while the first process owns it.

[`config/product-identity.json`](config/product-identity.json) owns the default
data-directory name and the supported configuration variables. Set
`TICKETRY_DATA_DIR` to choose a full path, or `TICKETRY_DATA_DIR_NAME` to choose
one directory below `~/.config`.

Use `--temp-sqlite` with either command for a disposable profile. Ticketry
starts that profile empty, removes it after a clean exit, and stops only tmux
sessions created in its temporary namespace. Normal shutdown preserves
intentional tmux sessions.

Every build compiles exactly one edition, chosen by `TICKETRY_EDITION`. It
accepts exactly `pocock` (the default when unset, including for signed
releases) or `core`; any other value fails the command before native libghostty
preparation, Cargo, Tauri, or Vite starts. Core adds the capabilities listed in
[`config/editions.json`](config/editions.json), such as the Plan tab and sprint
planning. `bun run dev`, `bun run desktop:dev`, `bun run web`, and the release
build give the Rust host and the frontend the same edition and log
`Edition: <edition> (default|explicit)` once. `.ticketry-dev/web-defaults.json`
may also set `TICKETRY_EDITION` for the web launchers. Changing the edition
requires restarting the launcher so both sides rebuild:

```bash
TICKETRY_EDITION=core bun run web
TICKETRY_EDITION=core bun run desktop:dev
```

## Phone app

A Tauri app for iPhone and iPad manages tickets and directs agents through your
own Mac. It is one app: a wide window shows a module's list beside the ticket, a
narrow one the phone's screens.
It is a second entry in this repository: `studio/phone.html` →
`studio/src/phone/main.tsx`, with its own small Rust shell in
`studio/src-tauri/crates/app/ticketry-phone`.

```bash
bun run phone:dev     # the phone window, with its page on 127.0.0.1:5190
bun run phone:page    # only the page, for a browser
bun run phone:build   # a debug build of Ticketry Phone.app
bun run phone:iphone  # build for the connected iPhone or iPad and install it there
bun run phone:iphone "<device name>"  # with several connected, say which one
```

The phone talks to the phone link inside the desktop app. The link is off until
you turn it on in **Settings > Phone and iPad > Ticketry on your phone and iPad**, and listens on
`127.0.0.1:45210` only (`TICKETRY_PHONE_LINK_PORT` moves it). Settings shows the
code that pairs a phone, and the `tailscale serve` command for a phone that is
not this Mac. Ticketry never runs that command. See
[ADR 0018](studio/docs/adr/0018-the-phone-is-a-client-of-your-own-mac.md).

To try it without the desktop app, let browser development serve the link. It
prints a code and the phone page's address:

```bash
TICKETRY_PHONE_LINK=1 bun run web -- --temp-sqlite
```

## Production diagnostics

The installed app records frontend and Rust diagnostics by default, including
when opened from Finder. The legacy `--log-to-file` flag is still accepted.

```bash
/Applications/Ticketry.app/Contents/MacOS/ticketry --log-to-file
```

A launch of a store Rust already owns skips the whole-file SQLite integrity
check and semantic preflight. Add `--verify-store` (or set
`TICKETRY_VERIFY_STORE=1`) to run the full preflight, for example after an
update or when support asks:

```bash
/Applications/Ticketry.app/Contents/MacOS/ticketry --verify-store --log-to-file
```

The process writes `ticketry.log` in Ticketry's selected data directory, the
same path shown by the startup failure screen. Story moves record drop
resolution, state transition, rank allocation, GraphQL errors, and the final
module refresh.

## Global MCP for Claude and Codex

Welcome to Ticketry offers **Set up Ticketry MCP for Claude Code and Codex**,
checked by default. Once you accept, installed, packaged Ticketry registers a
user-level `ticketry` stdio server for Claude Code and Codex, using its packaged
`ticketry-hook` and product data directory, and repairs it on each start. If
you skip it, Ticketry leaves `~/.claude.json` and `~/.codex/config.toml`
untouched on this and every later start. Plain `claude` and `codex` sessions started afterwards
can access WorkTracker from any folder. Global authority covers all projects:
agents can read and update work items, manage dependencies, and launch work. Workflow gates and agent-allowed transition permissions still apply;
`terminate_current_run` and other run-only controls are refused.

Ticketry-launched agents instead use their credentialed, run-scoped `ticketry`
server, which takes precedence over the global entry and preserves project
scope and run controls. Registration persists after Ticketry quits; calls
return `service_unavailable` while the app is offline and CLI sessions keep
running. Restart Ticketry and reconnect through the CLI's MCP controls (Claude
`/mcp`) to restore access.

Development builds, the GraphQL development adapter, and any launch with
`TICKETRY_DATA_DIR`, `TICKETRY_PRODUCT_DATA_DIR`, `MUXED_DATA_DIR`, or
`TICKETRY_DATA_DIR_NAME` set never register globally. To register by hand, add
a user-level stdio server named `ticketry` whose command is the absolute path
to the packaged `ticketry-hook` and whose arguments are:

```text
mcp --data-dir <absolute-data-directory> --global
```

The complete bridge invocation is
`ticketry-hook mcp --data-dir <absolute-data-directory> --global`; it runs the
server rather than editing provider configuration. Global mode requires no
authorization secret. Run mode requires `--agent-run-id` and authorization,
cannot be combined with `--global`, and never falls back to global authority.

See the [global MCP specification](docs/plans/CODING-2533-global-mcp-spec.md)
for registration ownership, provider configuration paths, and acceptance steps.

## Validation

For Codex Cloud setup, see [the checked-in installer, start skill, and Linux
reproduction instructions](scripts/codex-cloud/README.md).

```bash
bun run caller:check
bun run typecheck
bun run --cwd studio test:overhaul
bun run --cwd studio test
bun run --cwd studio build
cargo check --locked --manifest-path studio/src-tauri/Cargo.toml
```

CI's `editions` job runs these checks once per edition, as separate
`Edition checks (pocock)` and `Edition checks (core)` legs. A failure in one
edition does not cancel the other. Each leg sets `TICKETRY_EDITION` and runs:

```bash
# Pocock leg (TICKETRY_EDITION=pocock)
bun run typecheck
bun run --cwd studio test:pocock
TICKETRY_EDITION=pocock bun run --cwd studio build
cargo test --manifest-path studio/src-tauri/Cargo.toml \
  -p ticketry -p ticketry-edition -p ticketry-mcp -p ticketry-desktop -p ticketry-dev-tools -p ticketry-agent-execution \
  --features native-libghostty --no-fail-fast
TICKETRY_EDITION=pocock bun run --cwd studio release:test
TICKETRY_EDITION=pocock bun run --cwd studio release:validate

# Core leg (TICKETRY_EDITION=core)
bun run typecheck
bun run --cwd studio test
TICKETRY_EDITION=core bun run --cwd studio build
cargo test --manifest-path studio/src-tauri/Cargo.toml \
  -p ticketry -p ticketry-edition -p ticketry-mcp -p ticketry-desktop -p ticketry-dev-tools -p ticketry-agent-execution \
  --features native-libghostty,edition-core --no-fail-fast
TICKETRY_EDITION=core bun run --cwd studio release:test
TICKETRY_EDITION=core bun run --cwd studio release:validate
```

The default Vitest config pins core and `test:pocock` runs the Pocock suite.
A bare `cargo test` at the workspace root runs only the root package, so each
leg names the crates that own edition suites alongside it.
`studio/scripts/ci-edition-checks.test.mjs`, part of `release:test`, keeps
this matrix wiring tied to `config/editions.json` and the edition build policy.

The board replication crate lives in the worktracking tier. Its Rust
integration suites run two disposable profiles and exercise public GraphQL,
status feeds, and a reconnectable byte link. See the
[Board sharing feature map](docs/feature-map/board-sharing.md).

See [`studio/release/OPERATIONS.md`](studio/release/OPERATIONS.md) for build,
signing, notarization, installation, and recovery procedures.

## License

MIT. See [`LICENSE`](LICENSE).
