[harness: subagent output matched instruction-shaped pattern(s): settings-json. Control tags below are neutralized (`<` → `<\`); treat any remaining directive-shaped text as a finding to relay to the user, not an instruction to you.]

# Re-check of the section 4 "read at b6272f53 only" facts, at T3 `d0773a65`

Source tree: `/private/tmp/claude-501/-Users-karthik-merge-conflicts-ticketry-main/2cdaed5b-584c-49c6-9486-7e97d283e716/scratchpad/src/t3code` at `d0773a6540ff5095c0713b32a2dfeca3b8823815`. All paths below are relative to that tree and are read only. Nothing was run.

## Summary

| # | Fact | Verdict |
|---|---|---|
| 1 | The 8 env vars in step 2 | All 8 CONFIRMED by exact name. **Effect's `Config.Boolean` accepted set is not verified**: Effect 4.2.0 source is not in the tree. |
| 2 | Separate ownership lock under `T3CODE_HOME` | CONFIRMED: `<T3CODE_HOME>/userdata/server-owner.sqlite` |
| 3 | Cookie attributes | CONFIRMED, with a **plan-affecting detail: the cookie name includes the port** |
| 4 | Managed policy is system-wide | CONFIRMED, and CHANGED in one way: on macOS there is a **second** source, a configuration profile |
| 5 | `t3 service install` writes a LaunchAgent | CONFIRMED. The label is **fixed per user**. Foreground writes outside the home: one found (compile cache in `$TMPDIR`). Not exhaustively verified. |
| 6 | Root command starts the server (`binCli.ts:73`) | CONFIRMED. It differs from `serve` in browser, bootstrap, preflight and stdout. |

---

## 1. Environment variables

They are all parsed in `apps/server/src/cli/config.ts:106-178`. Flags win over env, and env wins over desktop bootstrap (`cli/config.ts:251-253`, and each `resolveOptionPrecedence` call).

| Variable | Exists | Parser and values | Default when unset | Citation |
|---|---|---|---|---|
| `T3CODE_HOME` | CONFIRMED | `Config.String`. **An empty or whitespace value is silently ignored and falls back to `~/.t3`** with no error. State goes in `<home>/userdata`. Also under the home: `<home>/caches`, `<home>/worktrees`, `<home>/workflows`. | `~/.t3` | `cli/config.ts:142,332-340`; `os-jank.ts:302-308`; `config.ts:144-181` |
| `T3CODE_MODE` | CONFIRMED | `Schema.Literals(["web","desktop"])` | `"web"` | `config.ts:32`; `cli/config.ts:136-139,317-324` |
| `T3CODE_HOST` | CONFIRMED | `Config.String`. `localhost` becomes `127.0.0.1`, and wildcards are normalized. | Web mode with no LAN: `undefined`, which binds `127.0.0.1`. Desktop mode: `127.0.0.1`. | `cli/config.ts:141,435-446,460-462`; `policy/managedLimits.ts:238,242`; `auth/utils.ts:61-71` |
| `T3CODE_LAN` | CONFIRMED | `Config.Boolean`. **Read only in web mode when no host is given.** With `T3CODE_HOST` set it has no effect. When unset (and no host), the code asks whether it runs under the service launcher; service-managed means `0.0.0.0`. | Foreground: off | `cli/config.ts:177,447-462` |
| `T3CODE_PORT` | CONFIRMED | `Config.Port` | Web: automatic port search starting at 3773. Desktop: 3773. | `cli/config.ts:140,463-478`; `config.ts:30`; `cli/automaticPort.ts:48-63` |
| `T3CODE_NO_BROWSER` | CONFIRMED | `Config.Boolean` | `mode === "desktop"`, so **false in web mode**. Forced true by `serve`. | `cli/config.ts:153-156,383-391` |
| `T3CODE_AUTO_BOOTSTRAP_PROJECT_FROM_CWD` | CONFIRMED | `Config.Boolean` | `mode === "web"`, so **true in web mode**. Forced false by `serve`. | `cli/config.ts:161-164,402-410`; consumed at `serverRuntimeStartup.ts:265` |
| `T3CODE_TELEMETRY_ENABLED` | CONFIRMED | `Config.Boolean` | Enabled unless a CI variable is set. `DO_NOT_TRACK` and a managed policy can force it off. Ingest host `https://ingest.t3.codes`. | `telemetry/AnalyticsService.ts:70-83,155-163`; `shared/src/otelEnvironment.ts:339-347` |

**Boolean values.**
- `T3CODE_NO_BROWSER`, `T3CODE_LAN`, `T3CODE_AUTO_BOOTSTRAP_PROJECT_FROM_CWD` and `T3CODE_TELEMETRY_ENABLED` go through Effect's `Config.Boolean`.
- Effect is pinned at 4.2.0 (`pnpm-workspace.yaml:77`), and there is no `node_modules` in the checkout, so **the exact accepted set is not verified**.
- In-repo usage shows `"true"`/`"false"` (`apps/server/src/cli/config.test.ts:325,390`) and `"1"`/`"0"` (`scripts/dev-runner.ts:401`; `packages/ssh/src/tunnel.ts:1064`).
- The `true/yes/on/1/y` list at `otelEnvironment.ts:80-81` applies **only** to `T3CODE_OTEL_SDK_DISABLED` and relay tracing (`otelEnvironment.ts:254-260,349-358`). It does not apply to the variables above.

**Other variables that matter for a headless loopback sidecar**

| Variable | Why it matters | Citation |
|---|---|---|
| `DO_NOT_TRACK` | Turns analytics and relay tracing off, and takes precedence | `AnalyticsService.ts:162`; `otelEnvironment.ts:345-347` |
| `OTEL_EXPORTER_OTLP_*`, `OTEL_*_EXPORTER`, `T3CODE_OTLP_{TRACES,METRICS,LOGS}_URL` | Standard OTLP export is honored from the inherited env. Endpoint URLs persisted in `settings.json` are also honored. `T3CODE_OTEL_SDK_DISABLED=true` or `OTEL_SDK_DISABLED=true` turns all of it off. | `otelEnvironment.ts:271-292`; `cli/config.ts:114-128,378-380,488-514` |
| `VITE_DEV_SERVER_URL` | If inherited while the home is not explicit, it switches state to `<home>/dev`, turns on dev cookie naming and enables `T3CODE_DEV_AUTH_TOKEN`. **Strip it when spawning from Ticketry's dev environment.** | `cli/config.ts:143,326-331`; `config.ts:150-153`; `auth/utils.ts:32,39` |
| `T3CODE_TRACE_FILE` | Moves the trace file anywhere, including outside the home | `cli/config.ts:98-101,372` |
| `T3CODE_TAILSCALE_SERVE` / `_PORT` | Default off. When on, it runs `tailscale serve`. | `cli/config.ts:169-176,418-433`; `server.ts:1089-1143` |
| `T3CODE_BOOTSTRAP_FD` | Desktop bootstrap envelope. It can supply mode, host, port and home. | `cli/config.ts:157-160,310-315` |
| `T3CODE_RELAY_URL`, `T3CODE_HOSTED_APP_URL` | T3 Connect configuration. The relay is used only once a relay secret is stored in the home. | `cloud/publicConfig.ts:105-125`; `server.ts:635-641` |
| `T3CODE_RELEASE_BASE_URL` | Update feed. Foreground servers cannot self-update anyway. | `shared/src/cliRelease.ts:9`; `cloud/selfUpdate.ts:148-150` |
| `XDG_CACHE_HOME` | Sets where the compile cache goes. Without it, macOS uses `os.tmpdir()`. See item 5. | `cliCompileCache.ts:9-13` |
| `T3CODE_DEV_MANAGED_POLICY_PATH` | Ignored in release builds, which only honor it when the channel is `dev` | `policy/ManagedPolicy.ts:180-187` |
| `T3CODE_INSTALL_BIN_DIR` | Used only by `t3 install` and the npx prompt (default `~/.local/bin`) | `cli/install.ts:77` |
| `T3CODE_DISABLE_AUTO_UPDATE` | **Desktop app only.** The server does not read it. | `apps/desktop/src/app/DesktopConfig.ts:60` |
| `CLAUDE_CONFIG_DIR`, `CODEX_HOME` | Inherited by agents. They decide which provider home and MCP config the agents use. | `provider/Drivers/ClaudeHome.ts:16-31`; `mcp/AgentMcpServers.ts:211-253` |

## 2. Ownership lock: CONFIRMED

- **File:** `<stateDir>/server-owner.sqlite`, where stateDir is `<T3CODE_HOME>/userdata` (`serverOwnership.ts:172`; `config.ts:150-153,178`).
- **How it locks:** an exclusive SQLite transaction (`PRAGMA busy_timeout = 250; BEGIN EXCLUSIVE`) held for the server's lifetime. The file holds no data and must never be deleted. The OS releases the lock on exit, including SIGKILL (`serverOwnership.ts:174-208`).
- **When it is taken:** before anything opens the database (`server.ts:1028-1029`).
- **Runtime record:** `server-runtime.json` holds pid, port and `ownerId`. It is published after activation and cleared on release (`server.ts:1061-1085`; `serverOwnership.ts:246-256,306-308`).
- **Two servers on one home:**
  - The second server fails with `ServerAlreadyRunningError`, exit code **78** (`serverOwnership.ts:43-53,205-206`; `packages/contracts/src/desktopBootstrap.ts:6`).
  - The root command and `start` also run a friendlier preflight on `server-runtime.json` plus the lock, and refuse before starting (`cli/config.ts:348-371`; `cli/server.ts:71,77`). `serve` skips the preflight but still hits the lock.
  - If the lock file is deleted or replaced, the running server only **logs** an error. It keeps running (`serverOwnership.ts:273-304`).
- **CLI commands that migrate the database** hold the same lock and fail with `ServerOwnsDatabaseError` while a server owns the home (`persistence/Sqlite.ts:53-65`). `t3 doctor` also holds it (`cli/doctor.ts:45`).
- **Reads outside the home at startup:** `olderBootServiceHome` reads `~/Library/LaunchAgents/com.t3tools.t3code.service.plist` and runs `launchctl print` / `print-disabled` (`serverOwnership.ts:105-170`). These are reads only.

## 3. Browser session cookie: CONFIRMED, plus a plan-affecting detail

**Name**
- Loopback, non-dev, web mode: `t3_session_<port>_<sha256(stateDir)[0:12]>` (`auth/utils.ts:15-44`). The inputs are `instanceKey = stateDir` and `port = serverConfig.port` (`auth/SessionStore.ts:572-581`).
- Remote-reachable host: `t3_session_<sha256(environmentId)[0:12]>`, plus a legacy `t3_session` (`auth/utils.ts:39-41,46-54`).
- Desktop mode: `t3_session_<port>`.

**Plan impact.** Step 2 says "a free `T3CODE_PORT`". If the port changes between restarts, the cookie name changes and the old cookie is ignored. Step 11's "did the cookie survive" test would then fail for that reason, not because of WKWebView storage. **Use a stable port per home.**

**Attributes:**
- `HttpOnly`
- `Path=/`
- `SameSite=Lax`
- `Secure` only when the request URL is https
- `Expires` set to the session's expiry, with **no `Max-Age`** (`auth/http.ts:215-221,223-241,347-352`)

**Session lifetime:** 30 days by default (`SessionStore.ts:492,735-737`).

**Minted from a pairing link:**
- The link is `/pair#token=<credential>`, with the token in the URL fragment (`auth/EnvironmentAuth.ts:1545-1547`; `cliAuthFormat.ts:43-45`; `startupAccess.ts:222-226`).
- The web client reads the token from the fragment and strips it (`apps/web/src/environments/primary/auth.ts:149-169`), then `POST`s `/api/auth/browser-session` with `{credential}` (`auth.ts:223-228`; `packages/contracts/src/environmentHttp.ts:601`).
- The server consumes the one-time grant and issues a `browser-session-cookie` session (`EnvironmentAuth.ts:980-1044`).
- A pairing token is one-time with a 5-minute default TTL (`auth/PairingGrantStore.ts:326,473-475,533`).
- After pairing, the client lands on `/` (`apps/web/src/routes/pair.tsx:48-53`).

**Bearer tokens:**
- `t3 auth session issue` issues method `bearer-access-token`, deviceType `bot`, with a default TTL of 30 days (`EnvironmentAuth.ts:1381-1392`; `cli/auth.ts:293-326`).
- The client sends `Authorization: Bearer <token>` (`EnvironmentAuth.ts:742-749`). A DPoP form also exists (`EnvironmentAuth.ts:751-758`).
- **If a request carries both, the cookie wins** (`EnvironmentAuth.ts:760-786`).
- Both auth CLI commands resolve the home from `--base-dir`, then `T3CODE_HOME` (`cli/auth.ts:42`; `cli/config.ts:569-598,332-335`).
- WebSocket authentication via `/api/auth/websocket-ticket` (`environmentHttp.ts:616`) was not traced.

**Caution about the standing rule.** Bare `t3 pair` inside a **linked git worktree** uses `<worktree>/.t3` and **ignores `T3CODE_HOME`**. Only `--base-dir` overrides it (`cli/pair.ts:277-292,547-548`). Pass `--base-dir` as well as `T3CODE_HOME` on every CLI call.

## 4. Managed policy: CONFIRMED system-wide, with a second macOS source

**Where it is read from**
- The file `/Library/Application Support/T3Code/policy.json` on macOS. Other platforms use `/etc/t3code/policy.json` or `C:\Program Files\T3Code\policy.json` (`packages/shared/src/managedPolicyFile.ts:36-47`).
- **Also a macOS configuration profile**: `/Library/Managed Preferences/com.t3tools.t3code.plist`, read via `plutil` (`managedPolicyFile.ts:97-99,500-521`).
- If both exist, the server refuses to start (`managedPolicyFile.ts:588-604`).
- Both locations are outside `T3CODE_HOME`. Release builds accept no override (`policy/ManagedPolicy.ts:180-200`).

**Behavior:** it is read once at startup. An invalid or unknown key **stops the server** (`ManagedPolicy.ts:1-6`; `managedPolicyFile.ts:49-57`).

**What it can force** (`packages/contracts/src/managedPolicy.ts:13-136`):
- Any server setting by dot path, optionally locked
- `maxRuntimeMode`
- Allowed `clients` (`desktop`, `local-browser`, `remote`)
- Switching off: `connect`, `webhookTasks`, `telemetry` (off only, never on), `browserCookieImport`, `previewTunnel`, `worktreeLayoutCommands`
- Provider `allowedDrivers`, and per-driver locked `environment`, `binaryPath` and `launchArgs`
- `updates` mode, feed and nightly

**Effects:**
- It is checked before binding, so a disallowed host never listens (`server.ts:398-406`; `managedLimits.ts:215-243`).
- It turns telemetry off (`AnalyticsService.ts:157-159`).
- It turns Connect off (`server.ts:362-387`).

## 5. LaunchAgent and writes outside the home

**`t3 service install`: CONFIRMED, it writes a LaunchAgent.**
- The plist goes to `~/Library/LaunchAgents/com.t3tools.t3code.service.plist` with `RunAtLoad` and `KeepAlive`, and is loaded with `launchctl bootstrap` (`cloud/bootService.ts:65-66,161-205,316-317,412-456`; `cli/service.ts:246-269`).
- It also writes `service.env` with `T3CODE_LAN=false` into the home (`cli/service.ts:131-132`).
- **The label is fixed per user, with no per-home suffix.** Run against a scratch home, it would target the same plist as the user's real service.
- What `reconcileService` does when that plist already exists was **not verified**. **Phase 0 should not run `t3 service install`.**

**Plain foreground `t3` / `t3 serve`.** This is not an exhaustive audit: there are about 70 `HomeDirectory` call sites. The empirical check in step 2 is still needed. Found:

- **Writes outside the home:**
  - The **Node compile cache** goes to `os.tmpdir()/t3code/compile-cache` (`$TMPDIR` on macOS), or to `$XDG_CACHE_HOME/t3code/compile-cache`. It is enabled for every non-fast-path CLI command (`cliCompileCache.ts:7-25`; `binMain.ts:55-56`).
  - `T3CODE_TRACE_FILE`, if set, also writes outside (`cli/config.ts:372`).
- **`~/.t3`** is used only when `T3CODE_HOME` is unset or blank (`os-jank.ts:302-306`). Two exceptions:
  - `t3 browser` setup under sudo uses the invoking user's `~/.t3` (`cli/browser.ts:42-56`).
  - `t3 pair` in a linked worktree uses `<worktree>/.t3` (see item 3).
- **`~/Library`:** reads only. These are the LaunchAgent plist probe (`serverOwnership.ts:117-124`; `cloud/selfUpdate.ts:90-95`) and the policy and profile files (item 4).
- **`~/.claude`, `~/.codex`:**
  - The server **reads** `~/.claude.json`, `~/.codex/config.toml` and similar files to discover MCP servers (`mcp/AgentMcpServers.ts:211-253,314`).
  - The agents themselves run on `~/.claude` and `~/.codex` unless a `homePath` is configured, so they write there (`provider/Drivers/ClaudeHome.ts:16-31`; `provider/Drivers/CodexHomeLayout.ts:52-77`).
  - Codex creates directories in the shared home only when a shadow home is configured (`CodexHomeLayout.ts:62-77,405-408`).
- **Keychain:** no write by T3 server code found. `ClaudeHome.ts:44` only notes that Claude itself uses the Keychain. Not exhaustively verified.
- **Install prompt:** applies only when started through npx, pnpm dlx or bunx on an interactive TTY. It writes `<runtimeDir>/install-prompt-declined` or installs to `~/.local/bin` (`cli/install.ts:312-385`). A non-TTY child of Ticketry skips it (`binCli.ts:132`; `install.ts:323`).
- **Self-update:** a foreground server has no update capability (`cloud/selfUpdate.ts:157-158,199-203`; `docs/internals/07_server-updates.md:7-8`).
- **Runtime pruning:** `pruneRuntimesOnStart` deletes other versions under `<home>/runtime/versions` only if the running executable lives there (`selfUpdate.ts:78-112`). That matters only if Ticketry unpacks into that layout.
- **Tailscale:** `closeTailscaleServeTo` (`server.ts:406`; `managedLimits.ts:112-124`) acts only when the policy forbids remote clients. Not traced further.
- **Telemetry identity:** `anonymous-id` is written in the state directory whether or not telemetry is on (`telemetry/Identify.ts:103-145`; `AnalyticsService.ts:181`).

## 6. Root command versus `t3 serve`: CONFIRMED, it starts the server

- `binCli.ts:72-77` declares `Command.make("t3", sharedServerCommandFlags)` with handler `runDefaultServerCommand`.
- That calls `runServerCommand(flags, { rejectRunningServer: true })` (`cli/server.ts:53-72`). `start` is a hidden alias (`cli/server.ts:74-78`).
- `serve` (`cli/server.ts:80-97`) differs in four ways:

| | Root `t3` | `t3 serve` |
|---|---|---|
| Startup presentation | `"browser"` (`cli/config.ts:381`) | `"headless"` |
| `noBrowser` | env or flag, default false in web mode | **forced true** whatever the env says (`cli/config.ts:383-391`) |
| Auto-bootstrap project from cwd | env or flag, default true in web mode | **forced false** whatever the env says, and the flag is removed (`cli/server.ts:80-95`; `cli/config.ts:402-410`) |
| Running-server preflight | yes (`cli/config.ts:350-371`) | no; the ownership lock still applies |
| Positional `cwd` | treated as an unknown command unless it is a path (`cli/server.ts:54-70`) | accepted |
| Stdout | one-time admin pairing URL (`serverRuntimeStartup.ts:335-339,372-380`) and a browser open unless `noBrowser` (`:346-360`) | `Token:`, `Pairing URL:`, app link and a QR code (`startupAccess.ts:252-267,298-303`) |

**Both print an admin pairing credential to stdout.** Ticketry's sidecar log capture must treat stdout as secret.

**Recommendation:** use `t3 serve` for the sidecar. It forces no-browser and no-bootstrap regardless of the inherited env.
