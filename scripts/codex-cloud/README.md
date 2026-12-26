# Ticketry in Codex Cloud

This directory owns the reproducible setup for frontend and portable Rust work.
The supporting Rust GraphQL/browser adapter uses Ticketry's services and an
isolated SQLite profile. Native macOS checks remain in `.github/workflows/ci.yml`.

## Build from an enrolled Mac

Run from a Ticketry checkout. The installed command also works in older worktrees.

```bash
ticketry-cloud build . both
ticketry-cloud rust-test . core
ticketry-cloud features . pocock --selector projects
ticketry-cloud typecheck main core
bun run cloud build . both --dry-run
```

`build` runs the frontend and portable Rust binaries. Use `web` or `rust` for
just one. `check` runs the full Linux check script. See `ticketry-cloud --help`
for other suites. The launcher defaults to the current checkout and both
editions unless `TICKETRY_EDITION` selects one. A branch name selects the
published tip in ticketry-hq/ticketry and ignores local changes.

On an enrolled Mac, normal package scripts route frontend builds, typechecks,
full Vitest suites, acceptance, GraphQL drift and browser E2E through the
launcher. They keep the existing edition defaults. Pass a feature ID, a comma
list of IDs or one Playwright spec path for a narrower browser run. Unsupported
options stop before dispatch. Named Vitest files, feature listing and drift
inspection run locally. CI, Linux and unenrolled machines keep local behavior.

Cloud output is a verification report. Artifacts stay in Cloud. Tauri uses
`local:build` to populate its own dist. For an explicit local build use
`TICKETRY_LOCAL=1 bun run build`. Raw Cargo and direct tool invocations are
outside the package router. Use the launcher for portable Rust. A failed
request never triggers automatic local compilation.

### Snapshot and cache

With `.`, review tracked edits and stage intended new files before submitting.
The launcher uses a temporary index and sends the diff (including unstaged
tracked edits) as private task input via stdin. It never pushes a ref. It
rejects untracked files, conflicts, binary changes, non-UTF-8 input, diffs
over 24,000 bytes and common secret patterns. This filter cannot identify
every secret. Inspect your diff first. Ignored files are excluded unless
tracked. For a large change, use an already reviewed published ref or an
explicit local run.

The Cloud agent checks the detached base and Git tree before running commands.
The launcher requires a successful CLI exit and a final success line from the
agent. This is an agent report, not a replacement for required CI. Matching
requests share a host lock. Results under `~/Library/Caches/ticketry-cloud`
are reused for ten minutes after success or thirty seconds after failure.
The cache key includes the environment, Git inputs, edition and commands.

### Enroll machines

Use Python 3.9+ and Git. On the host, verify that the signed-in Codex CLI can
use `codex exec --cloud --env "$ENV_ID"` in the intended private environment.
Install with the same CLI environment ID.

```bash
python3 -B scripts/codex-cloud/coordinator/install.py --env-id "$ENV_ID"
```

For a second Mac, create a dedicated Ed25519 key under
`~/.config/ticketry-cloud/build_ed25519` and pin the verified host key in
`~/.config/ticketry-cloud/known_hosts`. Keep the directory private. On the
host, authorize only the client public key in `~/.ssh/authorized_keys` using
this prefix with the absolute installed path and a space before the key.

```text
restrict,command="/absolute/home/.local/bin/ticketry-cloud --serve"
```

On the client run the following with the pinned SSH hostname.

```bash
python3 -B scripts/codex-cloud/coordinator/install.py --host user@host
ticketry-cloud typecheck main core
```

The host must be reachable and awake. The client can submit build requests
including source patches, so authorize only trusted machines. No Codex login
is copied. Remove the dedicated authorized key to revoke access. Reinstall
on both machines after updating coordinator code. The installer updates
a marked block in existing Codex, Claude and Gemini configuration directories.
Restart existing agent sessions to pick up new instructions.

Run focused checks without contacting Cloud with these commands.

```bash
python3 -B -m unittest discover -s scripts/codex-cloud/coordinator
node --test scripts/codex-cloud/route.test.mjs
```

## Create the environment

Make these files available on the GitHub branch used for environment setup.
In **Settings > Codex Cloud > Environments > Create environment**, select
`ticketry-hq/ticketry` and use the following setup request:

> Prepare Ticketry for frontend and portable Rust development on Debian/Ubuntu
> Linux. Install Node.js 22, then run `bash scripts/codex-cloud/install.sh` from
> the repository root. Use `scripts/codex-cloud/start/SKILL.md` as the start skill.
> Test the prepared environment with `bash scripts/codex-cloud/check.sh all`.
> Report any failing checks and macOS-only checks separately before publishing.

The **Install script** field should call:

```bash
bash scripts/codex-cloud/install.sh
```

Use the instructions in [start/SKILL.md](start/SKILL.md) for the **Start skill**.
Keep the environment private initially. Review the setup report and publish
after the checks pass; start a fresh task to verify the published environment.

The current hosted flow documents an install script and start skill, rather
than a repository Dockerfile or a cloud configuration manifest that it imports
automatically. [Official OpenAI documentation](https://learn.chatgpt.com/docs/environments/cloud-environments)

## Dependencies and access

- Node 22 and Bun 1.4.2 match desktop CI. Install Bun before running the setup script; dependencies use `bun.lock` with a frozen install.
- Rust and SeaORM CLI versions come from the checked-in toolchain and Cargo
  lockfile. The installer prepares rustfmt and clippy, the SQLite code generator,
  Chromium, tmux, and [Tauri's Linux prerequisites](https://v2.tauri.app/start/prerequisites/).
- Allow package-manager downloads, GitHub, Rust toolchain downloads, Chromium
  downloads, and Debian/Ubuntu package mirrors. During setup, inspect failed
  downloads for their exact redirect/CDN hosts and add those hosts if needed.
  Rust Git dependencies use GitHub HTTPS, so package-manager access alone may
  be insufficient.
- No application secrets, production database, Postgres server, signing keys,
  or personal provider logins are part of the base environment. Private Git
  dependencies require separately configured GitHub access.
- The Git dependency stays pinned to its commit in `bun.lock`.

## Work and validation

```bash
bash scripts/codex-cloud/start.sh
bash scripts/codex-cloud/check.sh frontend
bash scripts/codex-cloud/check.sh rust
bash scripts/codex-cloud/check.sh graphql
bash scripts/codex-cloud/check.sh e2e
bash scripts/codex-cloud/check.sh e2e e2e/features/projects.spec.ts
```

Run the startup command only for interactive inspection. It stays in the
foreground and uses temporary SQLite data; stop it with SIGTERM or Ctrl-C.
The frontend URL and data directory are printed at startup. Logs go to
`.ticketry-dev/logs/ticketry.log`. Playwright manages a separate temporary
profile and runtime, so a running inspection server is not a prerequisite.

The cloud scripts build the default Pocock edition. Set `TICKETRY_EDITION` to
`pocock` or `core` to choose explicitly; it is passed through unchanged to the
Bun launcher, frontend build, and Playwright web server, which resolve it with
`studio/scripts/edition-build-policy.mjs`. The direct Cargo calls in
`install.sh` and `check.sh rust` source [`edition.sh`](edition.sh), which adds
`--features edition-core` only for `core`, prints `Edition: <edition>
(default|explicit)`, and exits before installing or building on any other
value. Prepare and check with the same edition so Rust caches match:

```bash
TICKETRY_EDITION=core bash scripts/codex-cloud/install.sh
TICKETRY_EDITION=core bash scripts/codex-cloud/check.sh all
TICKETRY_EDITION=core bash scripts/codex-cloud/start.sh
```

`check.sh` defaults to the frontend checks. `all` also runs portable Rust tests,
generated-contract drift checks, and browser E2E. Provider-launch tests may
require additional CLI installations and authentication; a test failure is
not permission to supply production credentials or change product behavior.

The Rust checks exclude `ticketry` and `ticketry-desktop`, avoiding the shipping
shell's native resources/sidecar staging. This also excludes root integration
and boundary tests; those remain in macOS CI along with native terminal tests,
desktop E2E, release packaging, signing, and notarization. A passing cloud suite
does not replace those checks.

When bun.lock changes, run `bun install --frozen-lockfile` in the affected task.
Use `cargo --locked` with the checked-out Rust lockfile. Only run the OS
installer during environment setup. Update and republish the environment
when the toolchain or system dependencies change. Published preparation and task
state are distinct; repository refresh preserves caches but does not rerun
installation/startup. [Environment lifecycle](https://learn.chatgpt.com/docs/environments/cloud-environments)

## Run implementation tasks

On a signed-in host, use `codex exec --cloud --env "$ENV_ID" -` and provide
the instructions on stdin. Include the repository, exact published ref,
scope and checks. Hosts upgraded from the original launcher can still use
`ticketry-cloud task "instructions" main`. The build-only SSH key does not
offer arbitrary task submission.

## Reproduce on Linux locally

The Dockerfile calls the same installer. Docker must have a running Linux
daemon. Build from the repository root:

```bash
docker build -f scripts/codex-cloud/Dockerfile -t ticketry-codex-cloud .
docker run --rm --init ticketry-codex-cloud bash scripts/codex-cloud/check.sh all
```

The image contains a source snapshot and prepared dependency/build caches.
Rebuild it after source or dependency changes. The companion ignore file
excludes local credentials, databases, dependencies, native libraries, and
build output. No production filesystem or Docker socket mount is needed.

Local verification of these scripts on macOS does not establish Linux or
published-cloud readiness. Complete the Docker or cloud setup checks before
using the environment as a validated starting point.
