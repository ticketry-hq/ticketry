[harness: subagent output matched instruction-shaped pattern(s): settings-json. Control tags below are neutralized (`<` → `<\`); treat any remaining directive-shaped text as a finding to relay to the user, not an instruction to you.]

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
- Per-thread switches: `ThreadToolOverrides.mcpServers: Record<name, boolean>`. "A thread switches servers, it never defines one" (`agentTools.ts:147-156`).
- Resolution order is environment, then project overrides, then thread overrides. Disabled servers are dropped (`apps/server/src/mcp/resolveAgentTools.ts:23-37`).

**Storage**
- File: `<T3CODE_HOME>/userdata/settings.json`.
  - `settingsPath: join(stateDir, "settings.json")` (`apps/server/src/config.ts:163`).
  - The state directory is `userdata` (`config.ts:152`).
  - The user doc confirms the path (`docs/user/tools.md:6-7`).
- The file accepts the usual snippet shape (`{command,args,env}` or `{url,headers,oauth}`). T3 converts it to `transport` when it reads the file, for both levels (`apps/server/src/serverSettings.ts:523-589`).
- Example of the file shape: `docs/user/tools.md:91-106`.
- Sensitive values go to T3's secret store. A value written into the file stays as written (`serverSettings.ts:1042`).
- Settings sent to clients blank only *sensitive* values. **A non-sensitive env value reaches every paired client** (`apps/server/src/mcpServerSecrets.ts:181-193`, `serverSettings.ts:195`).

**Ways to set a server headless**
- **No CLI command.** The top-level command list has nothing for MCP servers or settings (`apps/server/src/binCli.ts:78-115`).
- **Edit the file.** T3 watches it with a 100 ms debounce (`serverSettings.ts:1692-1695`). The doc says the file is read on save (`tools.md:7`).
- **WebSocket RPC `server.updateSettings`** with `{patch: ClientServerSettingsPatch}` (`packages/contracts/src/rpc.ts:653,1148-1155`).
  - `projectSettingsOverrides` in a patch replaces each project's whole override set (`settings.ts:1983-1995`).
  - `mcpServers` in a patch replaces entries one at a time; `null` removes one (`settings.ts:2093-2097`).
  - A project server that has a transport needs provider-manage scope (`settings.ts:2134-2155`).
  - A `sensitive` value sent this way moves to the secret store (`mcpServerSecrets.ts:206-226`).
- **T3's own MCP tool `t3_mcp_server_update`** with `{projectId?, name, server}` (`apps/server/src/mcp/toolkits/environment/handlers.ts:325-368`). It uses `updateProjectMcpServer`, which applies the change to the latest settings (`serverSettings.ts:380-384,452-457`).

**Can the entry be rewritten between launches, and when is it read?**
- It can be rewritten.
- Tools are resolved for each thread whenever `prepareMcpSession` runs: on session open (`apps/server/src/orchestration-v2/ProviderSessionManager.ts:3705`) and on thread attach (`ProviderSessionManager.ts:2168`).
- Each prepare re-reads settings (`ProviderSessionManager.ts:560-604,759`). The code comment says so directly: "the user's tools are re-read on every prepare so a reopened process picks up an edit" (`ProviderSessionManager.ts:804-806`).
- **So a rewrite is not limited to the next thread.** Any thread in that project that opens or reopens a session afterwards gets the new value. That includes:
  - an idle reopen: the idle timeout is 2 minutes for resumable providers, 30 minutes otherwise (`ProviderSessionManager.ts:96-98,670-678`);
  - a resume after a server restart;
  - a Codex resume, which re-applies the thread config (`apps/server/src/orchestration-v2/Adapters/CodexAdapterV2.ts:8939-8951`).
- Claude reopens its query when the `mcpServers` value changes (`ClaudeAdapterV2.ts:4330-4352`).
- `${NAME}` references are expanded from T3's own process environment, or the login shell, at each session. They are not per thread. If a variable is unset, that server is silently left out (`ProviderSessionManager.ts:508-533`, `apps/server/src/mcp/mcpEnvironmentReferences.ts:36-89`).

## 2. How servers reach each provider, and name clashes

**Claude**
- T3 builds `mcpServers` from the resolved servers plus its own `t3-code` HTTP server (`apps/server/src/orchestration-v2/Adapters/ClaudeAdapterV2.ts:3018-3081`).
- These are **not** passed in the query options. T3 removes them ("keep them out of SDK argv and inherited command environments", `ClaudeAdapterV2.ts:1851-1852`).
- After initialisation they are registered with `queryRuntime.setMcpServers(mcpServers)` (`ClaudeAdapterV2.ts:2003-2047`). Query logs record only the fact that servers exist (`ClaudeAdapterV2.ts:1428-1456`).
- **`settingSources` is never set on the agent's query.** It is used only in `resolveClaudeSettings` probes (`ClaudeAdapterV2.ts:4245,6575`).
- Whether Claude then loads `~/.claude.json` and `~/.claude/settings.json` servers depends on the defaults of SDK `^0.3.321` (`apps/server/package.json:37`). The SDK is not vendored here: **unverified.**
- T3's own docs and comments assume those servers do load:
  - "These servers come on top of the ones each agent loads from its own config" (`docs/user/tools.md:76-77`);
  - "Servers a provider already loads from its own config keep working untouched" (`agentTools.ts:15-17`);
  - "a user's settings.json env beats the process env in Claude Code" (`ClaudeAdapterV2.ts:2715`).

**Codex**
- T3's servers go into per-thread `thread/start` or resume config as `mcp_servers.<name>` objects, beside `t3-code` and `t3-code-direct` (`CodexAdapterV2.ts:1811-1828,1842-1871`).
- That thread config is Codex's session-flags layer, read alongside the user's `config.toml` (`CodexAdapterV2.ts:1829-1830`).
- The user's Codex home is used by default: `homePath` and `shadowHomePath` both default to `""`, `CODEX_HOME` is set only when a path is configured, and the direct layout is used otherwise (`settings.ts:765-787`, `CodexAdapterV2.ts:2110-2113`, `apps/server/src/provider/Drivers/CodexHomeLayout.ts:56-70`).
- T3 asks Codex for the stdio servers in its own config with `config/read` (cwd included), once per thread (`CodexAdapterV2.ts:2462-2478,8890`). **So `~/.codex/config.toml` servers do load.**

**Two servers with the same name (for example two named `ticketry`)**
- **Codex:** T3's key sits in the higher, per-thread layer. Whether Codex replaces the user's `[mcp_servers.ticketry]` table or merges into it is Codex behaviour and **not found here**. If it merges, args and env keys from the user's entry could survive.
- **Claude:** how servers added with `setMcpServers` rank against `~/.claude.json` servers is Claude CLI behaviour: **not found here.**
- **Isolation levers that exist:**
  - a per-instance Claude `homePath` sets `CLAUDE_CONFIG_DIR` (`settings.ts:841-849`, `apps/server/src/provider/Drivers/ClaudeHome.ts:44-45`, `docs/user/providers-claude.md:14`);
  - a per-instance Codex `homePath` sets `CODEX_HOME` (`settings.ts:765-775`).

  Each needs its own login, or a Codex shadow home.
- **Safest choice:** do not reuse the name `ticketry`. Treat any global `ticketry` server the agent can see as a separate problem.

## 3. Environment variables in the provider and its MCP children

- The variable is `T3CODE_THREAD_ID` (`apps/server/src/preview/PortScanner.ts:81`).
- **Not found:** `T3CODE_PROJECT_ID`, `T3CODE_RUN_ID`, or any per-run variable.

**Claude**
- `T3CODE_THREAD_ID` **is** in the environment of the Claude CLI process (`ClaudeAdapterV2.ts:1876-1895`, line 1888), together with `CLAUDE_CODE_TASK_LIST_ID`.
- The rest of that environment is the instance's environment merged over the host's (`ClaudeAdapterV2.ts:14757-14764,2543-2564`).
- Stdio servers get the env T3 configured for them (`ClaudeAdapterV2.ts:3071-3077`).
- Whether Claude's stdio MCP children also inherit the CLI's own environment, and with it `T3CODE_THREAD_ID`, is Claude CLI behaviour: **unverified.**

**Codex**
- One app-server serves every thread, so its own process environment has no thread id (`CodexAdapterV2.ts:1798,1943-1946`).
- T3 sets the id in two places:
  - shell commands get it through `shell_environment_policy.set.T3CODE_THREAD_ID` (`CodexAdapterV2.ts:1802`);
  - stdio servers that `config/read` finds in **Codex's own config** get `mcp_servers.<name>.env.T3CODE_THREAD_ID`, because "Codex starts the user's stdio MCP servers per thread, outside the shell policy" (`CodexAdapterV2.ts:1803-1809`).
- **Servers defined in T3's settings get only their configured env** (`CodexAdapterV2.ts:1849-1854`). So a T3-defined server running under Codex does **not** receive `T3CODE_THREAD_ID`.
- Side effect: a global `ticketry` stdio server in `~/.codex/config.toml` *does* receive `T3CODE_THREAD_ID` under T3. The Ticketry bridge can use that to detect it is running inside T3.

## 4. Workspace strategies and the agent's final working folder

- The launch input requires `workspaceStrategy` (`packages/contracts/src/orchestrationV2.ts:4369-4389`, field at 4380).
- The three strategies (`orchestrationV2.ts:858-881`):
  - `root` with optional `branch`;
  - `existing_worktree` with `worktreePath` and optional `branch`;
  - `worktree` with `baseRef`, `branch?`, `startFromOrigin?` and `repositories?`.
- **Working folder at each turn:** `cwd = thread.worktreePath ?? project.workspaceRoot` (`apps/server/src/orchestration-v2/RuntimePolicy.ts:155-179`).
  - Claude resolves it with `realPath` (`ClaudeAdapterV2.ts:14798-14800`), so compare canonical paths; `/tmp` becomes `/private/tmp`.
  - Codex receives `runtimePolicy.cwd` at thread start (`CodexAdapterV2.ts:1791`).
- **When `root` is replaced:** only when the project is T3's **Scratch** project. `folderForThread` returns nothing for any other project (`apps/server/src/project/ManagedProjectFolders.ts:370-395`, check at 373-375). The replacement happens only on a first launch with no receipt (`apps/server/src/orchestration-v2/ThreadLaunchService.ts:1563-1578`). Scratch also turns `worktree` into `root` (`ThreadLaunchService.ts:1496-1500`).
- **`existing_worktree`:** `worktreePath` becomes `thread.worktreePath` (`ThreadLaunchService.ts:1582-1583,1626`).
  - With no `branch`, `launchBranch` gives `null`, so no LLM branch rename runs (`ThreadLaunchService.ts:340-343,764-774`).
  - **Not found in the code read:** any check that the path is a worktree of the project. The directory-exists check at `Orchestrator.ts:5089-5096` belongs to `thread.workspace.move`. Step 9 must test this.
- **`defaultThreadEnvMode`** applies only on T3's MCP and CLI path, when the caller names no strategy and is outside any thread (`apps/server/src/mcp/toolkits/project/handlers.ts:408-418`). The WebSocket `launchThread` always carries an explicit strategy.
- **Launch fields that pin the folder:**
  - a **non-Scratch** project, plus `{type:"existing_worktree", worktreePath:<canonical path>}` with no `branch`; or
  - a project whose `workspaceRoot` is the folder, plus `{type:"root"}`.

  In both cases avoid `worktree`, whose path T3 chooses.

## 5. Carrying a per-thread secret outside the transcript

- **The launch request has none.** Fields: `commandId`, `creationSource`, `threadId`, `reuseExistingThread`, `projectId`, `title`, `generateTitle`, `modelSelection`, `runtimeMode`, `interactionMode`, `workspaceStrategy`, `initialMessage` (`orchestrationV2.ts:4369-4389`).
- `initialMessage.context` holds composer records stored with the message (`packages/contracts/src/composerContext.ts:321-341`). It is not a secret channel.
- `toolOverrides` exists on `thread.create` (`orchestrationV2.ts:3466`) and on T3's internal launch input (`ThreadLaunchService.ts:117,1627-1629`). It is **not** in the WebSocket launch contract.
- A separate command sets it: `thread.tool-overrides.set` ("Replaces the thread's tool switches; the next turn starts a session with them", `orchestrationV2.ts:3588-3594`). A change detaches the thread's sessions (`Orchestrator.ts:5106-5110`). The auth scope this command needs was **not checked.**
- **Viable channel (candidate A′):** an MCP server entry with a `sensitive` env value, combined with per-thread overrides.
  - The value lives in the secret store.
  - Clients see it blank (`mcpServerSecrets.ts:181-193`).
  - Codex protocol logs blank every MCP env and header map (`CodexAdapterV2.ts:2072-2080`).
  - Claude logs do not include the servers (`ClaudeAdapterV2.ts:1428-1456`).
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
- Disabled servers are filtered out before resolution (`resolveAgentTools.ts:33`), so adding a server does not change other threads' tools.
- To revoke: remove the server, or switch the override off.
- Costs:
  - tool names become `mcp__ticketry-r<id>__…` (`agentTools.ts:20-23`), which affects Ticketry's prompts and allow-lists;
  - a provider-manage scope token is needed;
  - two things are unverified: that a launch with no message opens no session before the overrides land, and the scope `thread.tool-overrides.set` needs.

**B (the credential is in the transcript; the bridge finds the run by thread id): worse than the plan assumes.**
- Under Codex, a bridge defined in T3's settings gets **no** `T3CODE_THREAD_ID` (`CodexAdapterV2.ts:1803-1809` versus `1849-1854`).
- Under Claude it depends on unverified inheritance from the CLI.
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
- The launch request has no per-thread MCP field, but per-thread *switches* exist through `thread.tool-overrides.set` (`orchestrationV2.ts:3588-3594`). The plan's "not per thread" holds for definitions only.
- `docs/user/tools.md` is the authoritative description of the settings file shape and its watch behaviour.
