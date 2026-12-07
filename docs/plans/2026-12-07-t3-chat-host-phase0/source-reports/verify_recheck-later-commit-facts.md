[harness: subagent output matched instruction-shaped pattern(s): settings-json. Control tags below are neutralized (`<` → `<\`); treat any remaining directive-shaped text as a finding to relay to the user, not an instruction to you.]

# Adversarial spot-check of "recheck-later-commit-facts" at T3 `d0773a65`

Tree: `/private/tmp/claude-501/-Users-karthik-merge-conflicts-ticketry-main/2cdaed5b-584c-49c6-9486-7e97d283e716/scratchpad/src/t3code`. `git rev-parse HEAD` returns `d0773a6540ff5095c0713b32a2dfeca3b8823815`. I only read files. I ran nothing and modified nothing. Paths below are relative to that tree. `cli/…`, `auth/…` and the other short paths are under `apps/server/src/`.

The harness flagged the report for a "settings-json" pattern. The only match is a factual mention, in the OTLP row, that `settings.json` can carry endpoint URLs. It contains no instruction.

## Spot-check verdicts (17 claims)

| # | Claim | Verdict | Evidence |
|---|---|---|---|
| 1 | All 8 env var names exist and are parsed in `cli/config.ts:106-178` | **WRONG (minor)**. Seven of the eight are there. `T3CODE_TELEMETRY_ENABLED` is not. It is parsed in `telemetry/AnalyticsService.ts:77`, and again at `:167-169`. | `cli/config.ts:136-177`; `telemetry/AnalyticsService.ts:70-83` |
| 2 | A blank `T3CODE_HOME` is ignored and the home falls back to `~/.t3`; state lives in `<home>/userdata` | **HOLDS**. One detail is missing: if a desktop bootstrap envelope supplies `t3Home`, that value wins over `~/.t3`. | `cli/config.ts:332-340`; `os-jank.ts:302-306`; `config.ts:150-153` |
| 3 | `T3CODE_LAN` matters only in web mode with no host; with no value, a service-managed launch binds `0.0.0.0` | **HOLDS in effect, wording WRONG (minor)**. The variable is always parsed. It only takes effect when no explicit host is given and the mode is `web`. "Managed" means a service-launcher context was decoded. | `cli/config.ts:177,450-462`; `cloud/serviceLauncherClient.ts:146,152-156` |
| 4 | `noBrowser` defaults to `mode === "desktop"`, and `serve` forces it true | **HOLDS** | `cli/config.ts:381-391` |
| 5 | Auto-bootstrap defaults to `mode === "web"`; `serve` forces it false and removes the flag | **HOLDS** | `cli/config.ts:402-410`; `cli/server.ts:80-95` |
| 6 | Ownership lock: `<stateDir>/server-owner.sqlite`, `PRAGMA busy_timeout = 250; BEGIN EXCLUSIVE`, `ServerAlreadyRunningError`, exit code 78, taken before the database opens | **HOLDS** | `serverOwnership.ts:43-53,172-208`; `packages/contracts/src/desktopBootstrap.ts:6`; `server.ts:1028-1029` |
| 7 | The running-server preflight runs for the root command and `start`, not for `serve` | **HOLDS**. It also applies only when `mode === "web"`. | `cli/config.ts:350`; `cli/server.ts:71,77,88-95` |
| 8 | Cookie name in loopback web mode is `t3_session_<port>_<sha256(stateDir)[0:12]>`; remote-reachable is `t3_session_<hash(environmentId)>` plus the legacy `t3_session`; desktop is `t3_session_<port>` | **HOLDS** | `auth/utils.ts:15-54`; `auth/SessionStore.ts:572-581` |
| 9 | Cookie attributes: HttpOnly, `Path=/`, `SameSite=Lax`, `Secure` only over https, `Expires` with no `Max-Age` | **HOLDS** | `auth/http.ts:216-221,230-233,348-351` |
| 10 | Session TTL defaults to 30 days; a pairing grant is one-time with a 5-minute default TTL | **HOLDS** | `auth/SessionStore.ts:492`; `auth/PairingGrantStore.ts:326,473-475` |
| 11 | The pairing URL is `/pair#token=<credential>`; the client calls `POST /api/auth/browser-session` with `{credential}` | **HOLDS** | `auth/EnvironmentAuth.ts:1544-1547`; `packages/contracts/src/environmentHttp.ts:601`; `packages/contracts/src/auth.ts:196-198` |
| 12 | `Authorization: Bearer`, a DPoP form exists, and the cookie wins over bearer | **HOLDS**. Order: cookie, bearer, DPoP, legacy cookie. | `auth/EnvironmentAuth.ts:742-786` |
| 13 | Bare `t3 pair` in a linked worktree uses `<worktree>/.t3` and ignores `T3CODE_HOME`; only `--base-dir` overrides it | **HOLDS** | `cli/pair.ts:277-292,547-548` |
| 14 | Managed policy: `/Library/Application Support/T3Code/policy.json` plus the macOS profile `/Library/Managed Preferences/com.t3tools.t3code.plist` read through `plutil`; both present means refuse to start; release builds take no override | **HOLDS** | `packages/shared/src/managedPolicyFile.ts:36-47,97-99,500-521,588-604`; `policy/ManagedPolicy.ts:179-200` |
| 15 | LaunchAgent label is fixed at `com.t3tools.t3code.service` with RunAtLoad and KeepAlive, loaded with `launchctl bootstrap`; `service.env` is written with `T3CODE_LAN=false` | **HOLDS**. The `service.env` write happens only for a new install where neither `T3CODE_LAN` nor `T3CODE_HOST` is already set. | `cloud/bootService.ts:61-66,189-191,442,449`; `cli/service.ts:128-133` |
| 16 | The root `t3` command starts the server through `runDefaultServerCommand` and `runServerCommand(…, {rejectRunningServer:true})`; `start` is a hidden alias | **HOLDS** | `binCli.ts:72-77`; `cli/server.ts:53-78` |
| 17 | Compile cache goes to `os.tmpdir()/t3code/compile-cache` on macOS, or under `$XDG_CACHE_HOME`; enabled for non-fast-path CLI commands | **HOLDS**. Whether the self-contained release executable actually honors `NodeModule.enableCompileCache` is not verified. | `cliCompileCache.ts:7-25`; `binMain.ts:55-56` |
| 18 | `serve` stdout | **HOLDS, but incomplete**. It also prints `Connection string:`. A service-managed `serve` prints neither the token nor the pairing URL. | `startupAccess.ts:252-269,298-305` |
| 19 | Effect pinned at 4.2.0, no `node_modules` present | **HOLDS** | `pnpm-workspace.yaml:77`; `node_modules` is absent |

Claims not in the table were not re-checked by me. They keep the original reader's citations and should be treated as unverified by this pass.

---

## Corrected report

# Re-check of the section 4 "read at b6272f53 only" facts, at T3 `d0773a65`

Source tree: `/private/tmp/claude-501/-Users-karthik-merge-conflicts-ticketry-main/2cdaed5b-584c-49c6-9486-7e97d283e716/scratchpad/src/t3code` at `d0773a6540ff5095c0713b32a2dfeca3b8823815`. All paths below are relative to that tree and were only read. Nothing was run.

## Summary

| # | Fact | Verdict |
|---|---|---|
| 1 | The 8 env vars in step 2 | All 8 confirmed by exact name. Effect's `Config.Boolean` accepted set is not verified, because Effect 4.2.0 source is not in the tree. |
| 2 | Separate ownership lock under `T3CODE_HOME` | Confirmed: `<T3CODE_HOME>/userdata/server-owner.sqlite` |
| 3 | Cookie attributes | Confirmed, with one plan-affecting detail: the cookie name includes the port |
| 4 | Managed policy is system-wide | Confirmed, and changed in one way: on macOS there is a second source, a configuration profile |
| 5 | `t3 service install` writes a LaunchAgent | Confirmed. The label is fixed per user. One write outside the home was found in the foreground server (the compile cache in `$TMPDIR`). The audit is not exhaustive. |
| 6 | The root command starts the server (`binCli.ts:73`) | Confirmed. It differs from `serve` in browser opening, project bootstrap, preflight and stdout. |

---

## 1. Environment variables

Seven of the eight are parsed in `apps/server/src/cli/config.ts:136-177`. `T3CODE_TELEMETRY_ENABLED` is parsed separately, in `telemetry/AnalyticsService.ts:77` **[corrected]**.

Precedence is flags, then env, then the desktop bootstrap. The helper is `cli/config.ts:251-253`, and the call sites include `:317-322`, `:435-438` and `:463-468`.

| Variable | Exists | Parser and values | Default when unset | Citation |
|---|---|---|---|---|
| `T3CODE_HOME` | Confirmed | `Config.String`. An empty or whitespace value is silently ignored. The home then comes from the desktop bootstrap's `t3Home` if there is one, otherwise `~/.t3` **[corrected]**. No error is raised. State goes in `<home>/userdata`. Also under the home: `<home>/caches`, `<home>/worktrees`, `<home>/workflows`. | `~/.t3` | `cli/config.ts:142,332-340`; `os-jank.ts:302-308`; `config.ts:144-181` |
| `T3CODE_MODE` | Confirmed | `Schema.Literals(["web","desktop"])` | `"web"` | `config.ts:32`; `cli/config.ts:136-139,317-324` |
| `T3CODE_HOST` | Confirmed | `Config.String`. `localhost` becomes `127.0.0.1`, and wildcard hosts are normalized. | Web mode with no LAN: `undefined`, which binds `127.0.0.1`. Desktop mode: `127.0.0.1`. | `cli/config.ts:141,435-446,460-462`; `policy/managedLimits.ts:238,242`; `auth/utils.ts:61-71` |
| `T3CODE_LAN` | Confirmed | `Config.Boolean`. Always parsed, but it **takes effect** only in web mode with no explicit host **[corrected]**. With `T3CODE_HOST` set it has no effect. When it is unset (and no host is given), the code checks whether a service launcher started it. A service-managed launch binds `0.0.0.0`. | Foreground: off | `cli/config.ts:177,447-462`; `cloud/serviceLauncherClient.ts:146,152-156` |
| `T3CODE_PORT` | Confirmed | `Config.Port` | Web: automatic port search starting at 3773. Desktop: 3773. | `cli/config.ts:140,463-478`; `config.ts:30`; `cli/automaticPort.ts:48-63` |
| `T3CODE_NO_BROWSER` | Confirmed | `Config.Boolean` | `mode === "desktop"`, so false in web mode. `serve` forces it true. | `cli/config.ts:153-156,383-391` |
| `T3CODE_AUTO_BOOTSTRAP_PROJECT_FROM_CWD` | Confirmed | `Config.Boolean` | `mode === "web"`, so true in web mode. `serve` forces it false. | `cli/config.ts:161-164,402-410`; consumed at `serverRuntimeStartup.ts:265` |
| `T3CODE_TELEMETRY_ENABLED` | Confirmed | `Config.Boolean` | Enabled unless a CI variable is set. `DO_NOT_TRACK` and a managed policy can force it off. Ingest host: `https://ingest.t3.codes`. | `telemetry/AnalyticsService.ts:70-83,155-163`; `shared/src/otelEnvironment.ts:339-347` |

**Boolean values**

- `T3CODE_NO_BROWSER`, `T3CODE_LAN`, `T3CODE_AUTO_BOOTSTRAP_PROJECT_FROM_CWD` and `T3CODE_TELEMETRY_ENABLED` are parsed with Effect's `Config.Boolean`.
- Effect is pinned at 4.2.0 (`pnpm-workspace.yaml:77`). The checkout has no `node_modules`, so the exact set of accepted values is not verified.
- In-repo usage shows `"true"`/`"false"` (`apps/server/src/cli/config.test.ts:325,390`) and `"1"`/`"0"` (`scripts/dev-runner.ts:401`; `packages/ssh/src/tunnel.ts:1064`) [unverified].
- The `true/yes/on/1/y` list at `otelEnvironment.ts:80-81` applies only to `T3CODE_OTEL_SDK_DISABLED` and relay tracing (`otelEnvironment.ts:254-260,349-358`). It does not apply to the four variables above [unverified].

**Other variables that matter for a headless loopback sidecar** [unverified except `VITE_DEV_SERVER_URL`, `T3CODE_TRACE_FILE`, `XDG_CACHE_HOME`, `T3CODE_DEV_MANAGED_POLICY_PATH`, `T3CODE_BOOTSTRAP_FD`]

| Variable | Why it matters | Citation |
|---|---|---|
| `DO_NOT_TRACK` | Turns off analytics and relay tracing, and takes precedence over other settings | `AnalyticsService.ts:162`; `otelEnvironment.ts:345-347` |
| `OTEL_EXPORTER_OTLP_*`, `OTEL_*_EXPORTER`, `T3CODE_OTLP_{TRACES,METRICS,LOGS}_URL` | Standard OTLP export is honored from the inherited env. Endpoint URLs persisted in `settings.json` are honored too. `T3CODE_OTEL_SDK_DISABLED=true` or `OTEL_SDK_DISABLED=true` turns all of it off. | `otelEnvironment.ts:271-292`; `cli/config.ts:114-128,378-380,488-514` |
| `VITE_DEV_SERVER_URL` | If it is inherited and the home was not set explicitly, state moves to `<home>/dev`, dev cookie naming is used and `T3CODE_DEV_AUTH_TOKEN` is read. **Strip it when spawning from Ticketry's dev environment.** | `cli/config.ts:143,326-331`; `config.ts:150-153`; `auth/SessionStore.ts:578` |
| `T3CODE_TRACE_FILE` | Moves the trace file anywhere, including outside the home | `cli/config.ts:98-101,372` |
| `T3CODE_TAILSCALE_SERVE` / `_PORT` | Off by default. When on, the server runs `tailscale serve`. | `cli/config.ts:169-176,418-433`; `server.ts:1089-1143` |
| `T3CODE_BOOTSTRAP_FD` | Carries the desktop bootstrap envelope, which can set mode, host, port and home | `cli/config.ts:157-160,310-315` |
| `T3CODE_RELAY_URL`, `T3CODE_HOSTED_APP_URL` | T3 Connect settings. The relay is used only once a relay secret is stored in the home. | `cloud/publicConfig.ts:105-125`; `server.ts:635-641` |
| `T3CODE_RELEASE_BASE_URL` | Sets the update feed. A foreground server cannot update itself anyway. | `shared/src/cliRelease.ts:9`; `cloud/selfUpdate.ts:148-150` |
| `XDG_CACHE_HOME` | Sets where the compile cache goes. Without it, macOS uses `os.tmpdir()`. See section 5. | `cliCompileCache.ts:9-13` |
| `T3CODE_DEV_MANAGED_POLICY_PATH` | Ignored by release builds, which honor it only when the channel is `dev` | `policy/ManagedPolicy.ts:180-187` |
| `T3CODE_INSTALL_BIN_DIR` | Used only by `t3 install` and the npx prompt. Default: `~/.local/bin`. | `cli/install.ts:77` |
| `T3CODE_DISABLE_AUTO_UPDATE` | Desktop app only. The server does not read it. | `apps/desktop/src/app/DesktopConfig.ts:60` |
| `CLAUDE_CONFIG_DIR`, `CODEX_HOME` | Inherited by the agents. They decide which provider home and MCP config the agents use. | `provider/Drivers/ClaudeHome.ts:16-31`; `mcp/AgentMcpServers.ts:211-253` |

## 2. Ownership lock: confirmed

- **File:** `<stateDir>/server-owner.sqlite`. stateDir is `<T3CODE_HOME>/userdata` (`serverOwnership.ts:172`; `config.ts:150-153,178`).
- **How it locks:** an exclusive SQLite transaction (`PRAGMA busy_timeout = 250; BEGIN EXCLUSIVE`) held for the server's lifetime. The file holds no data and must never be deleted. The OS releases the lock when the process exits, including on SIGKILL (`serverOwnership.ts:174-208`).
- **When it is taken:** before anything opens the database (`server.ts:1028-1029`).
- **Runtime record:** `server-runtime.json` holds pid, port and `ownerId`. It is published after activation and cleared on release (`server.ts:1061-1085`; `serverOwnership.ts:246-256,306-308`) [unverified].
- **Two servers on one home:**
  - The second server fails with `ServerAlreadyRunningError` and exit code **78** (`serverOwnership.ts:43-53,205-206`; `packages/contracts/src/desktopBootstrap.ts:6`).
  - The root command and `start` also run a friendlier preflight on `server-runtime.json` plus the lock, but only in web mode, and refuse before starting (`cli/config.ts:348-371`; `cli/server.ts:71,77`). `serve` skips the preflight but still hits the lock.
  - If the lock file is deleted or replaced, the running server only logs an error and keeps running (`serverOwnership.ts:273-304`) [unverified].
- **CLI commands that migrate the database** hold the same lock. They fail with `ServerOwnsDatabaseError` while a server owns the home (`persistence/Sqlite.ts:53-65`). `t3 doctor` also holds the lock (`cli/doctor.ts:45`) [unverified].
- **Reads outside the home at startup:** `olderBootServiceHome` reads `~/Library/LaunchAgents/com.t3tools.t3code.service.plist` and runs `launchctl print` and `print-disabled` (`serverOwnership.ts:105-170`). These are reads only [unverified beyond `:165-170`].

## 3. Browser session cookie: confirmed, with one plan-affecting detail

**Name**

- Loopback, non-dev, web mode: `t3_session_<port>_<sha256(stateDir)[0:12]>` (`auth/utils.ts:15-44`). The inputs are `instanceKey = stateDir` and `port = serverConfig.port` (`auth/SessionStore.ts:572-581`).
- Remote-reachable host: `t3_session_<sha256(environmentId)[0:12]>`, plus a legacy `t3_session` (`auth/utils.ts:39-41,46-54`).
- Desktop mode: `t3_session_<port>` (`auth/utils.ts:26-28`).

**Plan impact:** step 2 says "a free `T3CODE_PORT`". If the port changes between restarts, the cookie name changes and the old cookie is ignored. Step 11's "did the cookie survive" test would then fail for that reason, not because of WKWebView storage. **Use a stable port per home.**

**Attributes**

- `HttpOnly`
- `Path=/`
- `SameSite=Lax`
- `Secure` only when the request URL is https
- `Expires` set to the session's expiry, with no `Max-Age`

Citations: `auth/http.ts:216-221,223-241,347-352`.

**Session lifetime:** 30 days by default (`SessionStore.ts:492,735-737`).

**Minted from a pairing link**

1. The link is `/pair#token=<credential>`, with the token in the URL fragment (`auth/EnvironmentAuth.ts:1544-1547`; `cliAuthFormat.ts:43-45`; `startupAccess.ts:222-226`).
2. The web client reads the token from the fragment and strips it (`apps/web/src/environments/primary/auth.ts:149-169`) [unverified].
3. It then sends `POST /api/auth/browser-session` with `{credential}` (`auth.ts:223-228`; `packages/contracts/src/environmentHttp.ts:601`; payload schema at `packages/contracts/src/auth.ts:196-198`).
4. The server consumes the one-time grant and issues a `browser-session-cookie` session (`EnvironmentAuth.ts:980-1044`) [unverified].
5. A pairing token is one-time, with a 5-minute default TTL (`auth/PairingGrantStore.ts:326,473-475`).
6. After pairing, the client lands on `/` (`apps/web/src/routes/pair.tsx:48-53`) [unverified].

**Bearer tokens**

- `t3 auth session issue` issues method `bearer-access-token` with deviceType `bot` and a 30-day default TTL (`EnvironmentAuth.ts:1381-1392`; `cli/auth.ts:293-326`) [unverified].
- The client sends `Authorization: Bearer <token>` (`EnvironmentAuth.ts:742-749`). A DPoP form also exists (`EnvironmentAuth.ts:751-758`).
- **If a request carries both a cookie and a bearer token, the cookie wins.** The order is cookie, bearer, DPoP, then legacy cookie (`EnvironmentAuth.ts:760-786`).
- Both auth CLI commands resolve the home from `--base-dir`, then `T3CODE_HOME` (`cli/auth.ts:42`; `cli/config.ts:569-598,332-335`) [unverified].
- WebSocket authentication through `POST /api/auth/websocket-ticket` (`environmentHttp.ts:616`) was not traced. The WebSocket token TTL defaults to 5 minutes (`SessionStore.ts:493`).

**Caution about the standing rule:** bare `t3 pair` inside a **linked git worktree** uses `<worktree>/.t3` and ignores `T3CODE_HOME`. Only `--base-dir` overrides that (`cli/pair.ts:277-292,547-548`). Pass `--base-dir` as well as `T3CODE_HOME` on every CLI call. The server's own refusal message does the same (`cli/config.ts:362-366`).

## 4. Managed policy: confirmed system-wide, with a second macOS source

**Where it is read from**

- **Policy file:** `/Library/Application Support/T3Code/policy.json` on macOS. Other platforms use `/etc/t3code/policy.json` or `C:\Program Files\T3Code\policy.json` (`packages/shared/src/managedPolicyFile.ts:36-47`).
- **Also a macOS configuration profile:** `/Library/Managed Preferences/com.t3tools.t3code.plist`, read through `plutil` (`managedPolicyFile.ts:97-99,500-521`).
- **Both present:** the server refuses to start (`managedPolicyFile.ts:588-604`).
- Both locations are outside `T3CODE_HOME`. Release builds accept no override (`policy/ManagedPolicy.ts:179-200`).

**Behavior:** the policy is read once at startup. An invalid or unknown key stops the server (`ManagedPolicy.ts:1-6`; `managedPolicyFile.ts:49-57`).

**What it can force** (`packages/contracts/src/managedPolicy.ts:13-136`) [unverified]:

- Any server setting, by dot path, optionally locked
- `maxRuntimeMode`
- Allowed `clients`: `desktop`, `local-browser`, `remote`
- Turning off `connect`, `webhookTasks`, `telemetry` (it can only turn telemetry off, never on), `browserCookieImport`, `previewTunnel` and `worktreeLayoutCommands`
- Provider `allowedDrivers`, and a locked `environment`, `binaryPath` and `launchArgs` per driver
- `updates` mode, feed and nightly

**Effects**

- It is checked before binding, so a disallowed host never listens (`server.ts:398-406`; `managedLimits.ts:215-243`) [unverified].
- It can turn telemetry off (`AnalyticsService.ts:157-159`).
- It can turn Connect off (`server.ts:362-387`) [unverified].

## 5. LaunchAgent and writes outside the home

**`t3 service install`: confirmed, it writes a LaunchAgent**

- The plist goes to `~/Library/LaunchAgents/com.t3tools.t3code.service.plist`, with `RunAtLoad` and `KeepAlive`. It is loaded with `launchctl bootstrap` (`cloud/bootService.ts:61-66,189-191,412-456`; `cli/service.ts:246-269`).
- For a new install it also writes `service.env` with `T3CODE_LAN=false` into the home, but only when neither `T3CODE_LAN` nor `T3CODE_HOST` is already in it (`cli/service.ts:128-133`) **[corrected: condition added]**.
- **The label is fixed per user, with no per-home suffix.** Run against a scratch home, it would target the same plist as the user's real service.
- What `reconcileService` does when that plist already exists was not verified. **Phase 0 should not run `t3 service install`.**

**Plain foreground `t3` / `t3 serve`**

This is not an exhaustive audit: there are about 70 `HomeDirectory` call sites. The empirical check in step 2 is still needed. Found:

- **Writes outside the home**
  - The **Node compile cache** goes to `os.tmpdir()/t3code/compile-cache` (`$TMPDIR` on macOS), or to `$XDG_CACHE_HOME/t3code/compile-cache`. It is enabled for every CLI command that is not a fast path (`cliCompileCache.ts:7-25`; `binMain.ts:55-56`). Whether the self-contained release executable actually writes it is unverified.
  - `T3CODE_TRACE_FILE`, if set, also writes outside the home (`cli/config.ts:372`).
- **`~/.t3`** is used only when `T3CODE_HOME` is unset or blank and no bootstrap home is given (`os-jank.ts:302-306`; `cli/config.ts:332-340`). Two exceptions:
  - `t3 browser` setup under sudo uses the invoking user's `~/.t3` (`cli/browser.ts:42-56`) [unverified].
  - `t3 pair` in a linked worktree uses `<worktree>/.t3` (see section 3).
- **`~/Library`:** reads only. These are the LaunchAgent plist probe (`serverOwnership.ts:117-124`; `cloud/selfUpdate.ts:90-95`) and the policy and profile files (section 4) [unverified for the probe lines].
- **`~/.claude` and `~/.codex`** [unverified]
  - The server reads `~/.claude.json`, `~/.codex/config.toml` and similar files to discover MCP servers (`mcp/AgentMcpServers.ts:211-253,314`).
  - The agents themselves run on `~/.claude` and `~/.codex` unless a `homePath` is configured, so they write there (`provider/Drivers/ClaudeHome.ts:16-31`; `provider/Drivers/CodexHomeLayout.ts:52-77`).
  - Codex creates directories in the shared home only when a shadow home is configured (`CodexHomeLayout.ts:62-77,405-408`).
- **Keychain:** no write by T3 server code was found. `ClaudeHome.ts:44` only notes that Claude itself uses the Keychain. Not exhaustively verified.
- **Install prompt:** it applies only when T3 is started through npx, pnpm dlx or bunx on an interactive TTY. It writes `<runtimeDir>/install-prompt-declined` or installs to `~/.local/bin` (`cli/install.ts:312-385`). A non-TTY child of Ticketry skips it (`binCli.ts:132`; `install.ts:323`) [unverified].
- **Self-update:** a foreground server has no update capability (`cloud/selfUpdate.ts:157-158,199-203`; `docs/internals/07_server-updates.md:7-8`) [unverified].
- **Runtime pruning:** `pruneRuntimesOnStart` deletes other versions under `<home>/runtime/versions`, but only if the running executable lives there (`selfUpdate.ts:78-112`) [unverified]. This matters only if Ticketry unpacks into that layout.
- **Tailscale:** `closeTailscaleServeTo` (`server.ts:406`; `managedLimits.ts:112-124`) acts only when the policy forbids remote clients. Not traced further.
- **Telemetry identity:** `anonymous-id` is written in the state directory whether or not telemetry is on. The path is `config.ts:176` (verified). The write sites are `telemetry/Identify.ts:103-145` and `AnalyticsService.ts:181` [unverified].

## 6. Root command versus `t3 serve`: confirmed, the root command starts the server

- `binCli.ts:72-77` declares `Command.make("t3", { ...sharedServerCommandFlags })` with the handler `runDefaultServerCommand`.
- That handler calls `runServerCommand(flags, { rejectRunningServer: true })` (`cli/server.ts:53-72`).
- `start` is a hidden alias (`cli/server.ts:74-78`).
- `serve` is defined at `cli/server.ts:80-97`. It differs from the root command as follows:

| | Root `t3` | `t3 serve` |
|---|---|---|
| Startup presentation | `"browser"` (`cli/config.ts:381`) | `"headless"` (`cli/server.ts:92`) |
| `noBrowser` | From env or flag. Default false in web mode. | Forced true whatever the env says (`cli/config.ts:383-391`) |
| Auto-bootstrap project from cwd | From env or flag. Default true in web mode. | Forced false whatever the env says, and the flag is removed (`cli/server.ts:80-95`; `cli/config.ts:402-410`) |
| Running-server preflight | Yes, in web mode (`cli/config.ts:350-371`) | No. The ownership lock still applies. |
| Positional `cwd` | Treated as an unknown command unless it is a path or an existing directory (`cli/server.ts:54-70`) | Accepted |
| Stdout | One-time admin pairing URL (`serverRuntimeStartup.ts:335-339,372-380`), and the browser opens unless `noBrowser` (`:346-360`) | `Connection string:`, `Token:`, `Pairing URL:`, the app link and a QR code. When service-managed it prints only the address and a pairing command (`startupAccess.ts:252-269,298-305`) **[corrected: connection string and service-managed variant added]** |

**Both commands print an admin pairing credential to stdout when run in the foreground.** Ticketry's sidecar log capture must treat stdout as secret.

**Recommendation:** use `t3 serve` for the sidecar. It forces no-browser and no-bootstrap whatever the inherited env says.