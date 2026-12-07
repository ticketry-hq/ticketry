[harness: subagent output matched instruction-shaped pattern(s): settings-json. Control tags below are neutralized (`<` → `<\`); treat any remaining directive-shaped text as a finding to relay to the user, not an instruction to you.]

# Adversarial check: mcp-env-identity (T3 at `d0773a65`)

T3 checkout: `/private/tmp/claude-501/-Users-karthik-merge-conflicts-ticketry-main/2cdaed5b-584c-49c6-9486-7e97d283e716/scratchpad/src/t3code`. `git rev-parse --short HEAD` gives `d0773a6540`. Nothing was run and no file was modified. All paths are relative to that checkout.

## Spot checks (22 claims)

Markers: HOLDS / WRONG / UNSUPPORTED. In the corrected report, `[corrected]` marks a fixed claim, `[added]` marks a checker finding, `[unverified]` marks a claim that depends on code not vendored here, and `[unverified by this check]` marks a claim this checker did not re-read.

| # | Claim | Verdict | Evidence |
|---|---|---|---|
| 1 | Stdio `{type:"stdio",command,args[],env:McpServerVariable[]}`; HTTP `{type:"http",url,headers[],oauth?}`; variable `{name,value,sensitive,valueRedacted?,storedAs?}`; `McpServerConfig={enabled default true, transport}` | HOLDS | `packages/contracts/src/agentTools.ts:49-57,60-65,96-101,107-110` |
| 2 | Name pattern `^[a-z][a-z0-9_-]*$`, max 48, `t3-code` / `t3-code-direct` reserved; no `cwd` (import lists it under `dropped`) | HOLDS | `agentTools.ts:25-41`, `agentTools.ts:260` ("Settings T3 keeps no place for, such as a working folder") |
| 3 | Settings file is `<T3CODE_HOME>/userdata/settings.json` | HOLDS, one exception | `apps/server/src/config.ts:150-153,163`. The state directory is `dev`, not `userdata`, when a dev URL is set and the base dir was not given explicitly (`config.ts:152`). `T3CODE_HOME` (or the equivalent CLI flag, `cli/config.ts:49`) makes the base dir explicit (`apps/server/src/cli/config.ts:142,332-335,346`), so Phase 0 gets `userdata` either way. A dev URL comes only from `--dev-url` or `VITE_DEV_SERVER_URL` (`cli/config.ts:53,143,326-327`). |
| 4 | WS RPC `server.updateSettings` takes `{patch: ClientServerSettingsPatch}` | HOLDS, incomplete | `packages/contracts/src/rpc.ts:653,1148-1155`. The payload also takes an optional `providerInstanceMutation` (`rpc.ts:1151`). |
| 5 | Patch `mcpServers` replaces one entry at a time, `null` removes it; `projectSettingsOverrides` replaces each project's whole set | HOLDS | `packages/contracts/src/settings.ts:1983,2093-2097` |
| 6 | Only a project server with a transport needs provider-manage scope | WRONG (incomplete) | Any environment-level `mcpServers` key in a patch also needs provider-manage scope: `key === "mcpServers"` sets `changesProviders` (`settings.ts:2134-2137`). Project entries need it only when they carry a transport (`settings.ts:2148-2154`). Switching an inherited server on or off needs only settings-write scope. |
| 7 | `t3_mcp_server_update` uses `updateProjectMcpServer`, which applies to the latest settings (`serverSettings.ts:380-384,452-457`) | WRONG (partly) | `updateProjectMcpServer` is used only when `projectId` is given (`apps/server/src/mcp/toolkits/environment/handlers.ts:333-347`). The environment-level path uses `McpSignIn.saveServer` instead (`handlers.ts:353-354`). `serverSettings.ts:452-457` is the **test layer** (`makeTest` starts at 403). The live implementation is `serverSettings.ts:1747-1750` (`updateAndPersistSettings`). The interface doc comment at `serverSettings.ts:380` says "set on the latest settings". |
| 8 | Every prepare re-reads settings: "the user's tools are re-read on every prepare so a reopened process picks up an edit" | HOLDS | `apps/server/src/orchestration-v2/ProviderSessionManager.ts:804-805`; per-thread resolution in `ProviderSessionManager.ts:560-603` calls `resolveAgentTools(settings, thread.projectId, thread.toolOverrides)` |
| 9 | Idle timeout: 2 min for resumable, 30 min otherwise | HOLDS | `ProviderSessionManager.ts:96-98,670-678` |
| 10 | `T3CODE_THREAD_ID` is the `AGENT_THREAD_ENV` constant and is set in the Claude CLI env | HOLDS | `apps/server/src/preview/PortScanner.ts:81`; `apps/server/src/orchestration-v2/Adapters/ClaudeAdapterV2.ts:1888` |
| 11 | Codex: shell gets it through `shell_environment_policy.set.T3CODE_THREAD_ID`; only stdio servers from `config/read` get `mcp_servers.<name>.env.T3CODE_THREAD_ID`; T3-defined servers get only their configured env | HOLDS | `CodexAdapterV2.ts:1798-1810`; `config/read` runs with `includeLayers:false` and the thread's cwd, with no thread (`CodexAdapterV2.ts:2462-2478`). It is inferred, not verified, that it therefore returns only Codex's user and project config and not T3's per-thread keys; that is Codex RPC behaviour, which is not vendored here [unverified]. T3 servers: `CodexAdapterV2.ts:1814-1816,1842-1854`. Caveat: when a T3-defined server has the same name as a stdio server in Codex's config, both the `.env.T3CODE_THREAD_ID` key and the T3 object are written for that name. How Codex merges them is not found here. |
| 12 | Launch input fields and the three workspace strategies | HOLDS | `packages/contracts/src/orchestrationV2.ts:4369-4389` (`workspaceStrategy` required at 4380; `initialMessage` needs `text` and `attachments`, `messageId`/`context` optional at 4381-4388); strategies at `orchestrationV2.ts:858-881` |
| 13 | `root` is replaced only for the Scratch project, on a first launch with no receipt; Scratch turns `worktree` into `root` | HOLDS | `apps/server/src/project/ManagedProjectFolders.ts:370-375`; `apps/server/src/orchestration-v2/ThreadLaunchService.ts:1563-1578,1496-1500` |
| 14 | `existing_worktree` with no `branch` gives a null branch and no LLM rename | HOLDS | `ThreadLaunchService.ts:340-343` (`launchBranch`: only `root` with no branch reads the checkout), `ThreadLaunchService.ts:764-774` (rename needs `branch !== null`) |
| 15 | `cwd = thread.worktreePath ?? project.workspaceRoot`; Claude applies `realPath` | HOLDS | `apps/server/src/orchestration-v2/RuntimePolicy.ts:155-178`; `ClaudeAdapterV2.ts:14798-14800` (falls back to the raw cwd if `realPath` fails) |
| 16 | `thread.tool-overrides.set {commandId, threadId, toolOverrides}`: "Replaces the thread's tool switches; the next turn starts a session with them"; a change detaches sessions | HOLDS, with an important omission | `orchestrationV2.ts:3588-3594`; detach at `apps/server/src/orchestration-v2/Orchestrator.ts:5106-5108,5174-5175`. **Omitted:** the command is **refused while the thread has unfinished work**: "A session's tools are fixed when it opens, and replacing it would end the run" / "Tools can change once the thread's current work finishes." (`Orchestrator.ts:5225-5236`). |
| 17 | `resolveAgentTools`: environment → project → thread, disabled dropped; "filtered out before resolution" (`resolveAgentTools.ts:33`) | WRONG (wording) | The `enabled` filter at `apps/server/src/mcp/resolveAgentTools.ts:32-33` runs **after** project and thread overrides are applied (`resolveAgentTools.ts:28-31`). That order is what lets a thread's `true` switch turn on a server that settings hold disabled (`agentTools.ts:148-151`; `packages/shared/src/agentTools.ts:45-49` sets `enabled` from the thread switch). The conclusion that a disabled server reaches only threads that switch it on still holds. |
| 18 | `settingSources` is never set on the agent's query; it is used only in `resolveClaudeSettings` probes | HOLDS, list incomplete | `ClaudeAdapterV2.ts:4245,6575`; also `apps/server/src/provider/ClaudeProvider.ts:277` and `apps/server/src/provider/ClaudeCodeModelRoutes.ts:53,65`. All are settings or capability probes; none is the agent's query. The SDK's default is **unverified** (SDK not vendored; `apps/server/package.json:37` `^0.3.321`). |
| 19 | `${NAME}` references: an unset variable means the server is "silently" left out | WRONG (wording) | The server is left out (`apps/server/src/mcp/mcpEnvironmentReferences.ts:32-35,83-86`), but T3 writes a server-log warning, "Left out MCP servers whose environment variables aren't set." (`ProviderSessionManager.ts:526-531`). No error reaches the client or the agent. |
| 20 | No CLI command for MCP servers or settings | HOLDS | `apps/server/src/binCli.ts:78-115`; `apps/server/src/cli/` has no settings or MCP command, and no file there mentions `mcpServers` or `updateSettings` |
| 21 | Non-sensitive values reach clients; sensitive ones are blanked | HOLDS | `apps/server/src/mcpServerSecrets.ts:181-193`; `apps/server/src/serverSettings.ts:195` |
| 22 | Watcher has a 100 ms debounce | HOLDS | `serverSettings.ts:1692-1695` |

No claim was rated UNSUPPORTED. Claims that rest on vendor code not in this tree carry `[unverified]` below.

**New, load-bearing for G1 (not in the original report):**
- **A Claude MCP registration failure does not stop the session.** If `setMcpServers` fails, T3 logs `orchestration-v2.claude-mcp-servers-unavailable` and continues (`ClaudeAdapterV2.ts:2030-2046`, with `orElseSucceed` at 2034). Only a timeout fails the query (`ClaudeAdapterV2.ts:2035-2038`). So a run can start without its credential server. The pass test ("the credential must be in place before the first prompt can call a tool") must therefore check that the server is actually present, not just configured.
- **T3 config cannot revoke a running session.** Tools are fixed when a session opens (`Orchestrator.ts:5229`), and `thread.tool-overrides.set` is refused mid-run (`Orchestrator.ts:5225-5236`). Removing the server from settings reaches the thread only at its next prepare (`ProviderSessionManager.ts:804-805`). "Loses write authority when its run ends" therefore has to be enforced by Ticketry invalidating the credential on its own side.

---

# Corrected report

# Phase 0B inputs: T3 at `d0773a65` (Gate G1)

All paths are relative to the T3 checkout at `d0773a65` unless they start with `ticketry:`. Nothing was run and no file was modified. "Not found" means it is not in this tree. "Unverified" means it depends on code that is not vendored here: the Claude Agent SDK and CLI, or Codex.

## 1. MCP server settings: schema, storage, headless writes

**Schema**
- Stdio transport: `{type:"stdio", command, args[], env: McpServerVariable[]}` (`packages/contracts/src/agentTools.ts:60-65`).
- HTTP transport: `{type:"http", url, headers[], oauth?}` (`agentTools.ts:96-101`).
- Each variable is `{name, value, sensitive, valueRedacted?, storedAs?}` (`agentTools.ts:49-57`).
- Server: `McpServerConfig = {enabled (default true), transport}` (`agentTools.ts:107-110`).
- **There is no `cwd` field.** When T3 imports a server from an agent's own config, it lists a working folder under `dropped` (`agentTools.ts:260`).
- Names must match `^[a-z][a-z0-9_-]*$`, up to 48 characters. `t3-code` and `t3-code-direct` are reserved (`agentTools.ts:25-41`).
- Environment-wide servers: `ServerSettings.mcpServers` (`packages/contracts/src/settings.ts:1694-1695`).
- Per-project servers: `projectSettingsOverrides[<projectId>].mcpServers`, as `McpServerProjectOverride = {enabled, transport?}` (`settings.ts:1302-1304`, `agentTools.ts:113-128`).
  - An entry with a transport adds a server, or replaces the environment server of the same name.
  - An entry without one only switches the inherited server on or off.
  - These entries are merged per name over the environment's list, not as a whole replacement (`settings.ts:1302-1303`).
- Per-thread switches: `ThreadToolOverrides.mcpServers: Record<name, boolean>`. "A thread switches servers, it never defines one" (`agentTools.ts:147-156`). [corrected] A thread's `true` turns a server on "even where settings have it off" (`agentTools.ts:148-149`).
- Resolution order is environment, then project overrides, then thread overrides. Disabled servers are dropped last, after the thread switches apply (`apps/server/src/mcp/resolveAgentTools.ts:23-37`). [corrected]

**Storage**
- File: `<T3CODE_HOME>/userdata/settings.json`.
  - `settingsPath: join(stateDir, "settings.json")` (`apps/server/src/config.ts:163`).
  - The state directory is `userdata` (`config.ts:152`). [corrected] It is `dev` when a dev URL is set and the base directory was not given explicitly (`config.ts:150-153`). `T3CODE_HOME` makes the base directory explicit (`apps/server/src/cli/config.ts:142,332-335,346`), so it gives `userdata`.
  - The user doc confirms the path (`docs/user/tools.md:6-7`).
- The file accepts the usual snippet shape (`{command,args,env}` or `{url,headers,oauth}`). T3 converts it to `transport` when it reads the file, for both levels (`apps/server/src/serverSettings.ts:523-589`). [unverified by this check]
- Example of the file shape: `docs/user/tools.md:91-106`. [unverified by this check]
- Sensitive values go to T3's secret store. A value written into the file stays as written (`serverSettings.ts:1042`).
- Settings sent to clients blank only *sensitive* values. **A non-sensitive env value reaches every paired client** (`apps/server/src/mcpServerSecrets.ts:181-193`, `serverSettings.ts:195`).

**Ways to set a server headless**
- **No CLI command.** The top-level command list has nothing for MCP servers or settings (`apps/server/src/binCli.ts:78-115`).
- **Edit the file.** T3 watches it with a 100 ms debounce (`serverSettings.ts:1692-1695`). The doc says the file is read on save (`tools.md:7`).
- **WebSocket RPC `server.updateSettings`** with `{patch: ClientServerSettingsPatch, providerInstanceMutation?}` (`packages/contracts/src/rpc.ts:653,1148-1155`). [corrected: optional second field]
  - `projectSettingsOverrides` in a patch replaces each project's whole override set (`settings.ts:1983-1995`).
  - `mcpServers` in a patch replaces entries one at a time; `null` removes one (`settings.ts:2093-2097`).
  - [corrected] **Any** environment-level `mcpServers` change needs provider-manage scope (`settings.ts:2134-2137`). A project server needs it only when it has a transport (`settings.ts:2148-2154`). Switching an inherited server on or off for a project needs only settings-write scope.
  - A `sensitive` value sent this way moves to the secret store (`mcpServerSecrets.ts:206-226`).
- **T3's own MCP tool `t3_mcp_server_update`** with `{projectId?, name, server}` (`apps/server/src/mcp/toolkits/environment/handlers.ts:325-368`). [corrected] With `projectId` it calls `updateProjectMcpServer` (`handlers.ts:344-346`), which is implemented live at `serverSettings.ts:1747-1750` (interface and doc at `serverSettings.ts:380-384`; the lines `452-457` cited before are the test layer). Without `projectId` it calls `McpSignIn.saveServer` (`handlers.ts:353-354`).

**Can the entry be rewritten between launches, and when is it read?**
- It can be rewritten.
- Tools are resolved for each thread whenever `prepareMcpSession` runs: on session open (`apps/server/src/orchestration-v2/ProviderSessionManager.ts:3705`) and on thread attach (`ProviderSessionManager.ts:2168`).
- Each prepare re-reads settings (`ProviderSessionManager.ts:560-604,759`). The code comment says so directly: "the user's tools are re-read on every prepare so a reopened process picks up an edit" (`ProviderSessionManager.ts:804-806`).
- **So a rewrite is not limited to the next thread.** Any thread in that project that opens or reopens a session afterwards gets the new value. That includes:
  - an idle reopen: the idle timeout is 2 minutes for resumable providers, 30 minutes otherwise (`ProviderSessionManager.ts:96-98,670-678`);
  - a resume after a server restart;
  - a Codex resume, which re-applies the thread config (`apps/server/src/orchestration-v2/Adapters/CodexAdapterV2.ts:8939-8951`). [unverified by this check]
- Claude reopens its query when the `mcpServers` value changes: the live-query reuse key includes `mcpServers` (`ClaudeAdapterV2.ts:4330-4352`).
- [added] A live session's tools do not change: "A session's tools are fixed when it opens" (`apps/server/src/orchestration-v2/Orchestrator.ts:5229`).
- `${NAME}` references are expanded from T3's own process environment, or the login shell, at each session. They are not per thread. If a variable is unset, that server is left out, with only a server-log warning and no error to the client (`ProviderSessionManager.ts:508-533`, warning at 526-531; `apps/server/src/mcp/mcpEnvironmentReferences.ts:32-89`). [corrected: not silent]

## 2. How servers reach each provider, and name clashes

**Claude**
- T3 builds `mcpServers` from the resolved servers plus its own `t3-code` HTTP server (`apps/server/src/orchestration-v2/Adapters/ClaudeAdapterV2.ts:3018-3081`).
- These are **not** passed in the query options. T3 removes them ("keep them out of SDK argv and inherited command environments", `ClaudeAdapterV2.ts:1851-1852`).
- After initialisation they are registered with `queryRuntime.setMcpServers(mcpServers)` (`ClaudeAdapterV2.ts:2003-2047`). Query logs record only the fact that servers exist (`ClaudeAdapterV2.ts:1428-1456`). [unverified by this check: 1428-1456]
- [added] **A failed registration does not stop the session.** An error from `setMcpServers` is turned into a warning, `orchestration-v2.claude-mcp-servers-unavailable`, and the session goes on (`ClaudeAdapterV2.ts:2034,2042-2046`). Only a timeout fails it (`ClaudeAdapterV2.ts:2035-2038`). A Claude run can therefore start without its credential server.
- **`settingSources` is never set on the agent's query.** It is used only in settings and capability probes: `ClaudeAdapterV2.ts:4245,6575`, `apps/server/src/provider/ClaudeProvider.ts:277`, `apps/server/src/provider/ClaudeCodeModelRoutes.ts:53,65`. [corrected: list completed]
- Whether Claude then loads `~/.claude.json` and `~/.claude/settings.json` servers depends on the defaults of SDK `^0.3.321` (`apps/server/package.json:37`). The SDK is not vendored here: **unverified.** [unverified]
- T3's own docs and comments assume those servers do load:
  - "These servers come on top of the ones each agent loads from its own config" (`docs/user/tools.md:76-77`);
  - "Servers a provider already loads from its own config keep working untouched" (`agentTools.ts:15-17`);
  - "a user's settings.json env beats the process env in Claude Code" (`ClaudeAdapterV2.ts:2715`). [unverified by this check]

**Codex**
- T3's servers go into per-thread `thread/start` or resume config as `mcp_servers.<name>` objects, beside `t3-code` and `t3-code-direct` (`CodexAdapterV2.ts:1811-1828,1842-1871`).
- That thread config is Codex's session-flags layer, read alongside the user's `config.toml` (`CodexAdapterV2.ts:1829-1830`).
- The user's Codex home is used by default: `homePath` and `shadowHomePath` both default to `""`, `CODEX_HOME` is set only when a path is configured, and the direct layout is used otherwise (`settings.ts:765-787`, `CodexAdapterV2.ts:2110-2113`, `apps/server/src/provider/Drivers/CodexHomeLayout.ts:56-70`). [CodexHomeLayout lines unverified by this check]
- T3 asks Codex for the stdio servers in its own config with `config/read` (cwd included, `includeLayers:false`), once per thread (`CodexAdapterV2.ts:2462-2478,8890`). **So `~/.codex/config.toml` servers do load.** [unverified] This rests on the comment "Codex starts the user's stdio MCP servers per thread" (`CodexAdapterV2.ts:1803`); Codex's own loading code is not vendored here.

**Two servers with the same name (for example two named `ticketry`)**
- **Codex:** T3's key sits in the higher, per-thread layer. Whether Codex replaces the user's `[mcp_servers.ticketry]` table or merges into it is Codex behaviour and **not found here**. If it merges, args and env keys from the user's entry could survive. [added] For a clashing name T3 also writes `mcp_servers.ticketry.env.T3CODE_THREAD_ID` beside the `mcp_servers.ticketry` object in the same config map (`CodexAdapterV2.ts:1803-1809,1814-1816`), so a clash is not even a clean replacement on T3's side.
- **Claude:** how servers added with `setMcpServers` rank against `~/.claude.json` servers is Claude CLI behaviour: **not found here.**
- **Isolation levers that exist:**
  - a per-instance Claude `homePath` sets `CLAUDE_CONFIG_DIR` (`settings.ts:841-849`, `apps/server/src/provider/Drivers/ClaudeHome.ts:44-45`, `docs/user/providers-claude.md:14`);
  - a per-instance Codex `homePath` sets `CODEX_HOME` (`settings.ts:765-775`, `CodexAdapterV2.ts:2112`).

  Each needs its own login, or a Codex shadow home.
- **Safest choice:** do not reuse the name `ticketry`. Treat any global `ticketry` server the agent can see as a separate problem.

## 3. Environment variables in the provider and its MCP children

- The variable is `T3CODE_THREAD_ID` (`apps/server/src/preview/PortScanner.ts:81`).
- **Not found:** `T3CODE_PROJECT_ID`, `T3CODE_RUN_ID`, or any per-run variable.

**Claude**
- `T3CODE_THREAD_ID` **is** in the environment of the Claude CLI process (`ClaudeAdapterV2.ts:1876-1895`, line 1888), together with `CLAUDE_CODE_TASK_LIST_ID`.
- The rest of that environment is the instance's environment merged over the host's (`ClaudeAdapterV2.ts:14757-14764,2543-2564`). [unverified by this check]
- Stdio servers get the env T3 configured for them (`ClaudeAdapterV2.ts:3071-3077`).
- Whether Claude's stdio MCP children also inherit the CLI's own environment, and with it `T3CODE_THREAD_ID`, is Claude CLI behaviour: **unverified.** [unverified]

**Codex**
- One app-server serves every thread, so its own process environment has no thread id (`CodexAdapterV2.ts:1798,1943-1946`).
- T3 sets the id in two places:
  - shell commands get it through `shell_environment_policy.set.T3CODE_THREAD_ID` (`CodexAdapterV2.ts:1802`);
  - stdio servers that `config/read` finds in **Codex's own config** get `mcp_servers.<name>.env.T3CODE_THREAD_ID`, because "Codex starts the user's stdio MCP servers per thread, outside the shell policy" (`CodexAdapterV2.ts:1803-1809`).
- **Servers defined in T3's settings get only their configured env** (`CodexAdapterV2.ts:1849-1854`). So a T3-defined server running under Codex does **not** receive `T3CODE_THREAD_ID`, unless a stdio server of the same name also exists in Codex's own config (`CodexAdapterV2.ts:1805-1806`). [corrected: edge case added]
- Side effect: a global `ticketry` stdio server in `~/.codex/config.toml` *does* receive `T3CODE_THREAD_ID` under T3. The Ticketry bridge can use that to detect it is running inside T3.

## 4. Workspace strategies and the agent's final working folder

- The launch input requires `workspaceStrategy` (`packages/contracts/src/orchestrationV2.ts:4369-4389`, field at 4380).
- The three strategies (`orchestrationV2.ts:858-881`):
  - `root` with optional `branch`;
  - `existing_worktree` with `worktreePath` and optional `branch`;
  - `worktree` with `baseRef`, `branch?`, `startFromOrigin?` and `repositories?`.
- **Working folder at each turn:** `cwd = thread.worktreePath ?? project.workspaceRoot` (`apps/server/src/orchestration-v2/RuntimePolicy.ts:155-179`).
  - Claude resolves it with `realPath` (`ClaudeAdapterV2.ts:14798-14800`), so compare canonical paths; `/tmp` becomes `/private/tmp`. If `realPath` fails, the raw path is used (`ClaudeAdapterV2.ts:14800`).
  - Codex receives `runtimePolicy.cwd` at thread start (`CodexAdapterV2.ts:1791`).
- **When `root` is replaced:** only when the project is T3's **Scratch** project. `folderForThread` returns nothing for any other project (`apps/server/src/project/ManagedProjectFolders.ts:370-395`, check at 373-375). The replacement happens only on a first launch with no receipt (`apps/server/src/orchestration-v2/ThreadLaunchService.ts:1563-1578`). Scratch also turns `worktree` into `root` (`ThreadLaunchService.ts:1496-1500`).
- **`existing_worktree`:** `worktreePath` becomes `thread.worktreePath` (`ThreadLaunchService.ts:1582-1583,1626`).
  - With no `branch`, `launchBranch` gives `null`, so no LLM branch rename runs (`ThreadLaunchService.ts:340-343,764-774`).
  - **Not found in the code read:** any check that the path is a worktree of the project. The directory-exists check at `Orchestrator.ts:5089-5096` belongs to `thread.workspace.move`. Step 9 must test this. [unverified by this check: not re-searched exhaustively]
- **`defaultThreadEnvMode`** applies only on T3's MCP and CLI path, when the caller names no strategy and is outside any thread (`apps/server/src/mcp/toolkits/project/handlers.ts:408-418`). The WebSocket `launchThread` always carries an explicit strategy.
- **Launch fields that pin the folder:**
  - a **non-Scratch** project, plus `{type:"existing_worktree", worktreePath:<canonical path>}` with no `branch`; or
  - a project whose `workspaceRoot` is the folder, plus `{type:"root"}`. With `root` and no branch, T3 records the folder's current branch (`ThreadLaunchService.ts:339-342`).

  In both cases avoid `worktree`, whose path T3 chooses.

## 5. Carrying a per-thread secret outside the transcript

- **The launch request has none.** Fields: `commandId`, `creationSource`, `threadId`, `reuseExistingThread`, `projectId`, `title`, `generateTitle`, `modelSelection`, `runtimeMode`, `interactionMode`, `workspaceStrategy`, `initialMessage` (`orchestrationV2.ts:4369-4389`).
- `initialMessage.context` holds composer records stored with the message (`packages/contracts/src/composerContext.ts:321-341`). It is not a secret channel. [unverified by this check: composerContext lines]
- `toolOverrides` exists on `thread.create` (`orchestrationV2.ts:3466`) and on T3's internal launch input (`ThreadLaunchService.ts:117,1627-1629`). It is **not** in the WebSocket launch contract.
- A separate command sets it: `thread.tool-overrides.set` ("Replaces the thread's tool switches; the next turn starts a session with them", `orchestrationV2.ts:3588-3594`). A change detaches the thread's sessions (`Orchestrator.ts:5106-5108,5174-5175`). [corrected citation] **[added] The command is refused while the thread has unfinished work:** "Tools can change once the thread's current work finishes." (`Orchestrator.ts:5225-5236`). The auth scope this command needs was **not checked.**
- **Viable channel (candidate A′):** an MCP server entry with a `sensitive` env value, combined with per-thread overrides.
  - The value lives in the secret store.
  - Clients see it blank (`mcpServerSecrets.ts:181-193`).
  - Codex protocol logs blank every MCP env and header map (`CodexAdapterV2.ts:2072-2080`).
  - Claude logs do not include the servers (`ClaudeAdapterV2.ts:1428-1456`); the MCP registration warning logs server names only (`ClaudeAdapterV2.ts:2028,2043-2046`).
  - Caveat: an agent with full filesystem access can still read T3's home.

## Verdict on the G1 candidates

**A, as written (one project entry rewritten before each launch): weak. It fails the pass test as stated.**
- Overrides are keyed by project (`resolveAgentTools.ts:28-35`), and every prepare re-reads them (`ProviderSessionManager.ts:804-806`).
- So rewriting the entry for thread 2 reaches thread 1 at its next idle reopen (2 minutes), resume or restart.
- Two concurrent threads in one project can therefore never keep separate credentials.
- Even with one live thread per project, a finished run's thread that the user continues picks up the *next* run's credential. That breaks "loses write authority when its run ends".
- It is safe only with one thread per project for its whole life, plus archiving or switching off old threads. The value must also be `sensitive`, or it reaches every paired client.

**A′, the variant to test first in step 8: promising, and supported by the code.**
- Add one server per run (for example `ticketry-r<id>`, within 48 characters) with `enabled:false` and the credential as a `sensitive` env value, using `server.updateSettings`.
- Launch with no `initialMessage`, dispatch `thread.tool-overrides.set {"ticketry-r<id>": true}`, then send the first message.
- The `enabled` filter runs after the thread switches are applied (`resolveAgentTools.ts:28-33`; `packages/shared/src/agentTools.ts:45-49`). So a disabled server reaches only threads that switch it on, and adding one does not change other threads' tools. [corrected wording]
- To revoke: remove the server, or switch the override off. [corrected] Neither reaches a session that is already running. Tools are fixed when a session opens (`Orchestrator.ts:5229`). `thread.tool-overrides.set` is refused while the thread has unfinished work (`Orchestrator.ts:5225-5236`). Removing the server from settings takes effect only at the thread's next prepare (`ProviderSessionManager.ts:804-806`). **Ticketry must revoke the credential on its own side when the run ends.** T3 config is only for hygiene.
- Costs:
  - tool names become `mcp__ticketry-r<id>__…` (`agentTools.ts:20-23`), which affects Ticketry's prompts and allow-lists;
  - a provider-manage scope token is needed, because environment-level `mcpServers` patches require it (`settings.ts:2134-2137`);
  - [added] under Claude, a failed `setMcpServers` registration lets the session continue without the server (`ClaudeAdapterV2.ts:2034,2042-2046`). Step 8 must confirm the server is present, not just configured, before the first tool call;
  - two things are unverified: that a launch with no message opens no session before the overrides land, and the scope `thread.tool-overrides.set` needs.

**B (the credential is in the transcript; the bridge finds the run by thread id): worse than the plan assumes.**
- Under Codex, a bridge defined in T3's settings gets **no** `T3CODE_THREAD_ID` (`CodexAdapterV2.ts:1803-1809` versus `1849-1854`).
- Under Claude it depends on unverified inheritance from the CLI. [unverified]
- It still leaks the credential to every paired device.
- Use it only if A′ fails.

**Step 7 must still settle:**
- whether Claude loads `~/.claude.json` and `settings.json` servers without `settingSources`;
- which server wins on a clash under Claude and under Codex;
- whether Claude's stdio children inherit `T3CODE_THREAD_ID`.

## Corrections to section 4 of the plan

- `T3CODE_THREAD_ID` **is** in the Claude adapter (`ClaudeAdapterV2.ts:1888`). The citation `CodexAdapterV2.ts:2140` is only a comment; the code that sets it is at 1802 and 1806.
- `root` is replaced only for the Scratch project (`ManagedProjectFolders.ts:373-375`).
- `defaultThreadEnvMode` applies only on the MCP path when no strategy is given (`handlers.ts:408-418`). The WebSocket launch requires `workspaceStrategy` (`orchestrationV2.ts:4380`).
- The launch request has no per-thread MCP field, but per-thread *switches* exist through `thread.tool-overrides.set` (`orchestrationV2.ts:3588-3594`). The plan's "not per thread" holds for definitions only. Those switches cannot change while a thread has unfinished work (`Orchestrator.ts:5225-5236`). [added]
- `docs/user/tools.md` is the authoritative description of the settings file shape and its watch behaviour.
