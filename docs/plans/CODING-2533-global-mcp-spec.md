# CODING-2533 implementation specification

Story: MCP server running across Codex and Claude. Every Claude Code and Codex session on this computer reaches the WorkTracker MCP while Ticketry is running.

Work item: `568cae49-edab-47fc-a762-40c55bcfba7b`. Specification date: 2026-10-10.

## Problem statement

The WorkTracker MCP is available only inside agent runs that Ticketry itself launches. Ticketry injects a run-scoped, credentialed server into each launch command. A Claude Code or Codex session that the user opens in an ordinary terminal, in any folder, has no WorkTracker server. It cannot list projects, read tickets, or move work through the workflow, even though Ticketry is running on the same machine and owns the data.

The user wants the server everywhere: "All claude and codex instances should be connected to ticketry, that is if ticketry is running and should be able to interact with the MCP server."

## Solution

Initial setup offers to register a `ticketry` MCP server in the user-level configuration of Claude Code and Codex. Setup is offered opt-out and recorded either way; only after the user accepts does the installed Ticketry desktop app register the server, at once and again (as repair) on every later start. A skipped or undecided installation never writes either file (scope amendment, 2026-10-10; CODING-2892). The registered server is the packaged `ticketry-hook` stdio bridge in a new explicit **global** mode, pointing at the product data directory. Any Claude or Codex session started afterwards loads it, wherever it was started.

Settings also offers **Global MCP** → **Set up global MCP** after a skipped or undecided setup. This explicitly records acceptance before using the same installation capability. After acceptance, **Retry global MCP setup** repeats registration immediately and reports the current result for each provider (2026-10-10 scope amendment; CODING-2893).

Accepted setup and Settings installation also validate each provider's configured connection once the listener is ready. Settings exposes **Check global MCP connections** to repeat validation without rewriting provider files. Registration and connection outcomes remain separate (CODING-2895 amendment, 2026-10-12).

While Ticketry is running, a global session can use the WorkTracker tools across all projects. Workflow gates still apply, as do agent-origin transition permissions, and run-only controls stay unavailable. While Ticketry is not running, the server stays registered and its calls fail promptly with the bridge's existing `service_unavailable` error. Nothing crashes, and the session itself keeps working.

Ticketry-launched agents are unchanged. They keep their run-scoped, credentialed `ticketry` server, which replaces the global one in that session for both providers.

## User stories

1. As a user running `claude` in any terminal and folder, I want the WorkTracker tools available, so that I can read and update tickets without launching the agent from Ticketry.
2. As a user running `codex` in any terminal and folder, I want the same WorkTracker tools, so that both of my coding agents behave alike.
3. As a user, I want initial setup to offer the server and set it up for me when I accept, so that I never edit `~/.claude.json` or `~/.codex/config.toml` by hand.
4. As a user, I want my other MCP servers and settings in those files left untouched, so that registering Ticketry never breaks my setup.
5. As a user, I want the registration to happen only once and to be idempotent, so that restarting Ticketry does not churn or reformat my configuration files.
6. As a user who moves or reinstalls Ticketry.app, I want the next start to repair the registered command path, so that the server keeps working.
7. As a user who has set `CLAUDE_CONFIG_DIR` or `CODEX_HOME`, I want Ticketry to register in the configuration those tools actually read, so that the server appears in my sessions.
8. As a user whose Claude or Codex configuration is locked, malformed, or of an unsupported shape, I want Ticketry to skip registration with a diagnostic rather than overwrite it, so that my files are never damaged.
9. As a user without Claude or Codex installed, I want Ticketry to skip that provider quietly, so that startup is unaffected.
10. As an agent in a global session, I want to list projects, modules, and tasks across every project, so that I can find work regardless of my working directory.
11. As an agent in a global session, I want to create, update, and comment on work items and record dependencies, so that I can interact with Ticketry fully.
12. As an agent in a global session, I want state changes to obey the same workflow graph and agent-allowed transition permissions as Ticketry-launched agents, so that the global entry cannot bypass the workflow.
13. As an agent in a global session, I want `terminate_current_run` and other run-only controls refused clearly, so that a session without a run cannot act as one.
14. As an agent in a global session, I want launches I trigger attributed to the global MCP caller, so that history shows where the action came from.
15. As a user, I want a session that I started while Ticketry was closed to keep working, with WorkTracker calls returning a clear `service_unavailable` error rather than hanging or crashing.
16. As a user, I want a Codex session to start normally when Ticketry is not running, so that a registered but offline server never blocks Codex startup.
17. As a user, I want a session to regain WorkTracker access after Ticketry starts, at the latest after reconnecting the server from the CLI's MCP controls, so that I do not lose my conversation.
18. As a user running a Ticketry-launched Claude agent, I want the agent to use only its run-scoped credentialed server, not the global one, so that its project scope and run identity still apply.
19. As a user running a Ticketry-launched Codex agent, I want the same guarantee, with no field of the global entry leaking into the run-scoped server, so that run credentials and settings are exactly what Ticketry chose.
20. As a user, I want Ticketry's internal data-only Codex execution and its resident Codex app-server to stay free of the global server, so that background helpers never open WorkTracker connections.
21. As a developer running `bun run desktop:dev` or an isolated data directory, I want development instances not to overwrite the user-level registration, so that my installed Ticketry keeps working.
22. As a developer, I want a credential-less, malformed, or failed run-mode handshake never to fall back to global mode, so that global authority is only ever claimed explicitly.
23. As a security-conscious user, I want the socket to remain accessible only to my user account and no secret to be written into any provider configuration file, so that global registration adds no new exposure.
24. As a maintainer, I want the bridge's help text and CLI to document global mode, so that people can register it by hand when needed.
25. As a maintainer, I want registration failures and outcomes traced at startup, so that support can see why a session lacks the server.
26. As a user who skips global MCP setup, I want Ticketry to leave both provider configuration files untouched on this and every later start, so that declining is honoured.
27. As a user who skipped setup, installed a provider later, or needs to repair registration, I want to enable or retry it from Settings and see a separate result for Claude Code and Codex, so that I can complete setup without restarting Ticketry or editing provider files blindly.
28. As a user, I want an automatic heartbeat after accepted installation and an explicit Settings connection check for each provider, so that configured but broken connections are detected with recovery guidance.

## Implementation decisions

### Bridge: explicit global mode

- Add a global mode to the `ticketry-hook mcp` subcommand: `ticketry-hook mcp --data-dir <absolute-path> --global`. `--global` and `--agent-run-id` are mutually exclusive, and exactly one is required. The existing run-mode invocation and its behaviour are unchanged.
- In global mode the bridge sends the listener's existing global envelope (`{"ticketry_mcp_auth":1,"mode":"global"}`) on every connection and reconnection. It neither reads nor requires `TICKETRY_MCP_AUTHORIZATION`. In run mode a missing authorization is still an error and never degrades to global.
- Global mode reuses the bridge's existing lifecycle: backoff reconnection, prompt `-32001 service_unavailable` while disconnected, initialize caching and replay, no request replay, and stdout carrying only protocol messages.
- The listener-side global mode, its scope handling, and its refusal of `terminate_current_run` without a bearer already exist and are not redesigned. Global-mode state transitions use the existing agent-origin path, so workflow graph gates and `agent_allowed` permissions apply. Launches keep the existing `mcp:global:<id>` request identity and caller attribution.

### Registrar: user-level provider configuration

- Add a focused global MCP registration capability to the provider crate, next to the existing directory-trust editors. It exposes one public operation that ensures the `ticketry` entry for a provider and returns an outcome: `registered`, `updated`, `unchanged`, `skipped` with a reason, or `failed` with a diagnostic. Re-export it from the crate's public API and update the API boundary contract test.
- **Claude.** Upsert top-level `mcpServers.ticketry` in Claude's application state file: `$CLAUDE_CONFIG_DIR/.claude.json` when set, otherwise `$HOME/.claude.json`. This is Claude's user scope. Reuse the existing Claude state locking, compare-and-swap atomic write, and JSON validation. Preserve every other key byte-for-byte where the format allows.
- **Codex.** Upsert `[mcp_servers.ticketry]` in `$CODEX_HOME/config.toml` when set, otherwise `$HOME/.codex/config.toml`. Use format-preserving TOML editing and the same atomic-exchange approach as Codex directory trust. Comments, ordering, and other servers must survive.
- **Entry shape.** The global entry is stdio, with `command` set to the resolved packaged hook-runner path and `args` set to `["mcp", "--data-dir", <product data directory>, "--global"]`. It carries no other fields: no `env`, `env_vars`, `cwd`, `required`, or timeouts, and never a secret. Codex must not mark it `required`; while Ticketry is offline the bridge refuses `initialize`, and a required server would block Codex startup.
- **Ownership and idempotence.** Write only when the entry is absent, or when it is recognisably Ticketry's: its command basename is `ticketry-hook` and its args contain `mcp` and `--global`. Write only when the command, the data directory, or the shape differs. A user-authored `ticketry` entry that is not recognisably Ticketry's is left alone, with outcome `skipped` (`foreign_entry`). Malformed files, unsupported shapes, and locks held past the existing bounded retry result in `skipped` or `failed` without any write.
- **Missing providers.** If the provider is not installed and its configuration file does not exist, skip it rather than creating a configuration tree for an absent tool. If the configuration file exists, register even when the CLI binary cannot be resolved.

### Desktop startup integration

- The setup decision is a host app setting (`app_settings` scope `host`, key `global_mcp_setup`, value `{"decision":"accepted"|"skipped"}`), written only through the restricted `update_global_mcp_setup_setting(decision)` mutation and read through `global_mcp_setup_setting`. An absent or unreadable row is undecided.
- Onboarding's Your agents step offers the choice as the **Set up Ticketry MCP for Claude Code and Codex** checkbox, checked by default. Get started records `accepted` or `skipped`; a restarted welcome restores a recorded skip. Accepting calls the main-window-only `desktop_apply_global_mcp_setup` command, which takes no argument, re-reads the persisted decision, awaits registration in the running process and returns per-provider outcomes. Browser development has no such command.
- The desktop app reads the decision after the composed runtime opens the database and runs registration for Claude and Codex once per process, as a non-blocking background step, only when the decision is `accepted`. Undecided and skipped starts report `skipped` with reason `setup_not_accepted`, write neither file, and leave the once-per-process start available for a later acceptance. Registration failure never delays readiness, the MCP listener, or launches. Each outcome is emitted as a startup trace event without secrets.
- Register only from the installed, packaged app using the product data directory. Development builds and any process with a data-directory override environment variable (`TICKETRY_DATA_DIR`, `TICKETRY_PRODUCT_DATA_DIR`, `MUXED_DATA_DIR`, `TICKETRY_DATA_DIR_NAME`) skip registration with reason `development_instance`, even after an acceptance. The GraphQL development adapter never registers.
- There is no unregistration on quit. The entry is harmless while Ticketry is down. A moved app is repaired on its next accepted start. An entry written before this amendment stays in place until the user removes it; Ticketry no longer repairs it without a recorded acceptance.

### Settings installation and retry (CODING-2893)

- The **Global MCP** Settings tab exposes keyboard-accessible **Set up global MCP** for a skipped or undecided installation. It saves `accepted` through the existing restricted app-setting write before invoking the shared desktop installation command. A failed decision save invokes no installation, retains the choice and exposes retry.
- Accepted installations expose **Retry global MCP setup**, including after reopening Settings or restarting. Explicit installation bypasses the automatic startup once-per-process guard and awaits the existing provider registrars; it does not duplicate their configuration writers or reset the guard. It rechecks persisted acceptance and development/product-data eligibility on every request.
- While saving or installing, show immediate progress and disable duplicate actions. When complete, report Claude Code and Codex separately as `registered`, `updated`, `unchanged`, `skipped` or `failed`, including reason/diagnostic and actionable guidance. One provider's failure must not hide the other's outcome or revoke accepted intent; retry reruns both idempotent registrars after the user resolves the problem.
- Foreign `ticketry` entries remain untouched. Guidance asks the user to inspect the existing entry before changing it. Missing providers, locked files, malformed/unsupported configuration and unavailable packaged hooks explain the next action without changing unrelated settings or exposing secrets.
- Browser development persists acceptance but reports both providers as `skipped` / `development_instance`, with guidance to use installed Ticketry. Desktop development and every data-directory override enforce the same exclusion. A visible successful decision save is not evidence that global provider configuration was installed.
- Registration outcomes establish configuration installation. Current connectivity is established only by the separate live validation below. Run-scoped precedence and global authority are unchanged.

### Configured connection validation (CODING-2895)

- After accepted onboarding setup, explicit Settings installation and accepted-start repair, validate Claude Code and Codex independently after listener startup is ready. Run this bounded work off the readiness path; one failed provider must not block the app, erase acceptance or hide the other provider's result.
- Resolve the actual user-level `ticketry` entry from the same provider configuration location used for installation, then launch its configured command and arguments with supported connection settings. Do not substitute the canonical packaged command, an assumed socket ping or registration success for this connection. Reject unsupported or invalid connection settings with a clear result rather than silently ignoring them.
- Initialize the configured stdio peer, send `notifications/initialized`, request `tools/call` for `mcp_ping`, and require the heartbeat's `status: "ok"` and `server: "ticketry"`. Bound initialization and heartbeat, cap protocol input and clean up the probe process on success, refusal, invalid response, early exit or timeout. Probe diagnostics never include configured environment values, credentials, raw stderr or protocol payloads.
- The stdio exchange has a 15-second total deadline and 64 KiB message limit; provider configuration reads are capped at 1 MiB and run off the async executor. Claude resolves command/argument/environment substitutions and its configured tool timeout plus `MCP_TIMEOUT`/`MCP_TOOL_TIMEOUT`. Codex applies command, arguments, environment overrides/forwarding, working directory, enabled/tool filters and startup/tool timeouts. Unsupported transports or settings, including selected-profile MCP overrides whose merge behavior cannot be reproduced, produce a refusal instead of a check of the base connection. On Unix, cleanup terminates the disposable process group and reaps its direct child, including on cancellation.
- Keep per-provider registration (`registered`, `updated`, `unchanged`, `skipped`, `failed`) and connection (`checking`, `connected`, `failed`, `skipped`) separate. A missing executable, offline listener, timeout, invalid response, missing provider/configuration or refused registration must explain recovery without claiming connected. Development and data-directory overrides remain excluded from global writes and live provider probes.
- An accepted installation exposes keyboard-accessible **Check global MCP connections** in Settings. It checks current configuration without accepting a skipped setup or rewriting registration. Show immediate **Checking connection…** for each provider, disable duplicate setup/check actions while pending, then show each outcome and actionable guidance. Connection feedback is transient; accepted intent remains persisted. Existing CLI sessions may still require their provider's MCP reconnect control.

### Run-scoped launches keep precedence

- Keep the server name `ticketry` for both the global and the run-scoped entries.
- **Claude.** This was verified on Claude Code 2.1.286 with marker-writing probe servers. A `--mcp-config` server named `ticketry` replaces a user-scope `ticketry` entry; only the run-scoped server process starts. No launch change is required, and `--strict-mcp-config` is not introduced, because it would drop the user's other servers.
- **Codex.** Additional CODING-2681 probes on codex-cli 0.162.0 show that `-c mcp_servers={ticketry={...}}` recursively merges tables: even `env={}` keeps arbitrary inherited environment keys. Repeated CLI overrides form one layer, so a scalar followed by a table in that layer does not reset the user entry. Setting every field is also invalid for stdio because HTTP-only fields are mutually exclusive. The user approved expanding the isolation design on 2026-10-10.
  - Prepare a private, stable profile named for the concrete run in the original `CODEX_HOME`. Copy the selected user profile, when present, and replace only its `mcp_servers.ticketry` with `[]`. This distinct profile layer replaces the entire lower-priority global entry before the run's CLI table supplies its canonical stdio fields.
  - Validate the original user profile against the existing catalog before substituting the prepared profile in fresh or resume argv. Preserve every other selected-profile setting and MCP entry. Keep `CODEX_HOME`, credentials, and provider conversation/session identities unchanged.
  - Fail the launch if preparation fails. Never modify the user's base configuration or original profile. Write owner-only generated files atomically and retain them while runs remain active; resume prepares its own run's profile. Generated profiles are runtime artifacts and must not be committed.
  - The registrar must still write only the canonical secret-free global shape. Golden tests lock the canonical CLI fields and prepared-profile selection; a real CLI check proves inherited fields are absent.
- Ticketry's non-interactive Codex processes must not load the global server. Data-only `codex exec` already uses `--ignore-user-config` and `mcp_servers={}`. The resident `codex app-server` retains the empty override and explicitly disables existing user MCP entries, preserving their valid transport shape; it remains a title read/rename helper that never starts, resumes, or forks threads, per ADR 0012. An empty table alone is not evidence of isolation. Missing user configuration is allowed, while unreadable or malformed configuration fails helper startup safely.

### Contracts and data

- No database migration or MCP tool-contract change. GraphQL gains the `global_mcp_setup_setting` query and the restricted `update_global_mcp_setup_setting` app-setting write, both over the existing `app_settings` model. The socket handshake protocol is unchanged; global mode already exists in version 1.
- Documentation: update the root and agent guidance where they describe provider MCP, and the bridge help text, to say that installed Ticketry registers a global `ticketry` server for Claude and Codex.

## Testing decisions

Good tests here assert externally observable behaviour: the bytes written to a configuration file, the arguments a launch produces, and what a socket client or the bridge's stdio peer sees. They do not assert private helpers. The seams below were agreed with the user.

1. **Bridge global mode (black box).** Run `ticketry-hook mcp --global` against a real in-process socket listener. Prove initialize, `list_projects`, and a cross-project read succeed. Prove `terminate_current_run` is refused. Prove an offline listener yields `-32001` and that reconnect works. Prove that `--global` with `--agent-run-id`, neither flag, or run mode without authorization all fail without connecting as global. Prior art: the hook crate's `mcp_bridge` and `mcp_runtime` integration tests and its CLI tests; the MCP crate's `connect_global` test support.
2. **Registrar (public provider API against temp files).** For both providers, test:
   - creation into empty or missing user configuration where appropriate;
   - idempotent `unchanged` on a second run, with identical bytes;
   - an `updated` repair after a command-path change;
   - preservation of unrelated servers, keys, comments, and ordering;
   - `foreign_entry` skip for a user-authored `ticketry`;
   - malformed or locked files left untouched;
   - honouring `CLAUDE_CONFIG_DIR` and `CODEX_HOME`;
   - no secret and no extra fields in the written entry.
   Prior art: the provider crate's Claude, Codex, and Gemini directory-trust tests and the desktop directory-trust command tests.
3. **Launch precedence.** Extend MCP launch golden tests to cover the canonical Codex fields and prepared profile on fresh and resume launches. Test the public profile-preparation API against temporary files, including preservation, idempotence, malformed input and symlinks. Exercise generated profile plus generated override with real `codex mcp list --json` and inherited `env`/`cwd` fields. Lock data-only `codex exec` isolation arguments and app-server spawn arguments for absent and present stdio/HTTP user entries. Keep the existing Claude `--mcp-config` golden expectations.
4. **Manual acceptance with real CLIs**, recorded as evidence in `docs/plans/`:
   - With installed Ticketry running, start plain `claude` and `codex` in an arbitrary folder outside every module. Call `list_projects` and `get_task_details` for a known key.
   - Quit Ticketry and confirm `service_unavailable` while the session keeps running.
   - Restart Ticketry, then reconnect (Claude `/mcp`) and confirm the calls succeed.
   - Launch an agent from Ticketry and confirm it reports run-scoped behaviour: a project-scoped `list_tasks`, and a working `terminate_current_run`.
5. **Settings UI and persisted decision.** Drive the production Settings tab and install/retry controls. Use public GraphQL read-back and reload to prove skipped → accepted intent; inject save/read failures only at the GraphQL network boundary in browser cases. Numbered Studio acceptance cases cover awaited progress, per-provider partial failure/retry and preserved acceptance through the runtime boundary. Browser cases use real development exclusions rather than mocked successful provider installation. The desktop shared installation seam uses temporary provider files to prove explicit retry after startup, foreign-entry preservation, idempotence and every development-data exclusion. Installed CLI discovery remains separate evidence under item 4.
6. **Configured connection and UI (CODING-2895).** Public probe tests use temporary provider configuration and real stdio peers to prove command/argument/settings resolution, initialize-before-heartbeat, strict response verification, bounded failures and process cleanup; they never invoke the developer's provider files. Numbered Studio acceptance drives checking, mixed success/failure, recovery guidance and explicit rerun through the runtime boundary. `@case-settings-global-mcp-connection-check` drives the real browser Settings action by keyboard, observes separate development exclusions, reloads and reruns while reading accepted intent back through GraphQL. `@case-mcp-bridge-authority-modes` initializes a real packaged bridge and verifies its heartbeat; this proves the bridge transport, not provider configuration discovery. Installed provider acceptance remains item 4; historical CODING-2684 CLI evidence does not prove the new automatic validation.

## Out of scope

- Gemini and Agy registration. Agy cannot expand environment secrets in its global config (CODING-1561 evidence); a global Gemini entry can follow later.
- Unregistration on uninstall or after a later skip. Settings installation/registration retry (CODING-2893) and the live heartbeat/check rerun (CODING-2895) are in scope.
- Read-only or working-directory-scoped global authority. Global sessions get full global access, as the user decided.
- Changing the handshake protocol, adding a TCP or HTTP transport, or a per-session credential for global sessions.
- Making Claude or Codex automatically re-initialize a server that failed while Ticketry was offline, beyond the CLIs' own reconnect controls.

## Setup opt-out acceptance (CODING-2892)

The 2026-10-10 scope amendment supersedes unconditional startup registration. These criteria are numbered as their tests are tagged.

1. **A1.** A fresh installation reads no setup decision through GraphQL or the startup reader (`studio/src-tauri/tests/global_mcp_setup_settings_graphql.rs`).
2. **A2.** `accepted` and `skipped` round-trip through the restricted write and are the values desktop startup reads (same file).
3. **A3.** Any other decision is rejected with `global_mcp_setup_setting_invalid` before a row is written (same file).
4. **A4.** An undecided or skipped packaged start reports `setup_not_accepted` for both providers and leaves both provider files byte-identical (`studio/src-tauri/crates/app/ticketry-desktop/src/desktop/global_mcp_registration_tests.rs`).
5. **A5.** A skipped start does not consume the once-per-process registration; a later acceptance registers both providers with the canonical global entry (same file).
6. **A6.** Development builds, unpackaged runs and every data-directory override still skip with `development_instance` when setup was accepted (same file, `overhaul-792`).
7. **A7.** Onboarding offers the setup checked; Get started records `accepted` and applies it once before the tour (`studio/src/test/globalMcpSetupOnboardingAcceptance.test.tsx`).
8. **A8.** Unchecking records `skipped` and never asks the desktop to register (same file).
9. **A9.** A failed save keeps Welcome with an alert, applies nothing, and a retry saves the same choice (same file).
10. **A10.** After a restart, a recorded skip is restored and stays skipped (same file).
11. **A11.** In the browser, accept, skip and reload persist the decision readable through GraphQL (`studio/e2e/features/onboarding.spec.ts`, `@case-onboarding-global-mcp-accept` and `@case-onboarding-global-mcp-skip-restart`).

Run-scoped precedence, global authority and the registrar's entry shape are unchanged; their seams above still apply to an accepted registration.

## Settings acceptance (CODING-2893)

- **Enable after skip:** open Settings from its production footer/keymap entry, select Global MCP and activate Set up global MCP by keyboard. Await progress, persist `accepted` through the restricted GraphQL write, and retain accepted intent after reload (`@case-settings-global-mcp-install`).
- **Failure and retry:** a failed decision read/save is visible and retryable; failed save leaves the prior decision unchanged. After restoring the real GraphQL boundary, retry accepts and survives reload. Desktop partial provider failure retains acceptance, displays each outcome and permits another explicit registration attempt in the same process (`studio/src-tauri/crates/app/ticketry-desktop/src/desktop/global_mcp_installation_tests.rs`).
- **Safety and evidence:** browser results are real development skips for both providers, never fabricated installation success. Numbered Studio acceptance establishes runtime/UI behavior; Rust temporary-file tests establish shared installer safety and retries. Neither establishes installed CLI discovery or live heartbeat success.

## Heartbeat acceptance (CODING-2895)

- **Actual configured connection:** resolve both providers' configured `ticketry` command, arguments and supported settings; initialize and verify `mcp_ping` through that connection. Unchanged registration is not connected. Missing configuration/provider, registration refusal, invalid configuration, unavailable executable, offline listener, timeout and invalid response produce distinct safe guidance and clean up the probe.
- **Automatic and explicit paths:** accepted setup/Settings installation and accepted startup repair perform bounded validation when the listener is ready. Settings repeats a check independently of registration and shows separate Claude Code/Codex checking and final results; mixed outcomes retain acceptance and allow rerun after recovery.
- **Evidence limits:** focused real-stdio transport tests prove the probe; runtime-boundary numbered acceptance proves UI behavior; browser cases prove production Settings action, development exclusion and persisted intent. None alone establishes installed Claude/Codex discovery, login or paid-provider launch. Historical manual CLI success is supplementary evidence only.

## Further notes

- Decisions confirmed by the user in the Ideas stage (2026-10-09): full global access; automatic registration on app start; Claude and Codex only. The test seams were confirmed in the Spec stage (2026-10-10).
- Probe evidence was gathered 2026-10-10 with temporary `CLAUDE_CONFIG_DIR` and `CODEX_HOME` directories in a scratch location; no user configuration was modified. Claude's `-p` probe stopped at login, but MCP servers had already started, which is enough for the precedence observation.
- Related design: `docs/plans/CODING-1550-mcp-socket-spec.md` (socket, bridge, global mode must be explicit) and `docs/plans/CODING-1561-mcp-release-evidence.md` (provider configuration evidence).
