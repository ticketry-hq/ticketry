# T3 evidence check: plan section 4, at commit `d0773a65`

T3 tree: `/private/tmp/claude-501/-Users-karthik-merge-conflicts-ticketry-main/2cdaed5b-584c-49c6-9486-7e97d283e716/scratchpad/src/t3code`. No files were modified and no t3 binary was run. Every path below is relative to the T3 tree unless it says otherwise.

## 0. Read first: the release was most likely built from `c0eed732`, not `d0773a65`

This is a strong inference from the evidence below, not a proven fact. One part of it is an inference about how npm provenance was recorded.

- **Tags point at `c0eed732`.**
  - `git tag --points-at c0eed732` returns `v0.1.14` and `v0.1.14-nightly.20261205.5772`.
  - No tag points at `d0773a65`.
  - `git describe --tags d0773a65` gives `v0.1.14-48-gd0773a6540`, so `d0773a65` is 48 commits after the v0.1.14 tag.
- **The release workflow builds the resolved ref, not the workflow's own commit.**
  - A stable `workflow_dispatch` builds the latest nightly's sha: `.github/workflows/release.yml:97-102`. Otherwise it uses `context.sha`: `:104-105`.
  - The bundle job checks out `preflight.outputs.ref`: `release.yml:536-538`. The npm launcher is built in that same job: `release.yml:628`.
  - The GitHub release's `target_commitish` is that same ref: `release.yml:994-995`, `1011-1012`.
  - `npm publish --provenance` is at `release.yml:1172`.
  - Inference: npm provenance records the workflow run's own `GITHUB_SHA`. If 0.1.14 was a stable dispatch, that would be main's head when it was dispatched, which explains `d0773a65`. The build itself would be the nightly commit `c0eed732`.
- **The downloaded binary matches `c0eed732`.** I only searched its bytes (`scratchpad/bin/t3-0.1.14-darwin-arm64/t3`, read-only `grep -a`):
  - It contains `CleanMessageSearchIndex` (migration 130) 4 times.
  - It contains `WorkflowRunResultPreviews` (migration 131) 0 times.
  - These names are migration record keys (`${id}_${name}`, `apps/server/src/persistence/Migrations.ts:283-289`), so minification would not remove them.
  - Neither commit hash appears in the binary.
- **The two commits differ in 197 files.** None of the files cited in the section 4 T3 table differ, except `apps/server/src/orchestration-v2/Adapters/CodexAdapterV2.ts`. In that file the cited lines are identical at both commits (checked with `git grep` at `c0eed732`). **Every row verdict below therefore holds at both commits.**
- **Version field.** `apps/server/package.json:3` says `"version": "0.1.13"` at both commits. The release version is injected by the workflow.

## 1. Database migration level

| Commit | Highest migration | Citation |
|---|---|---|
| `d0773a65` | **131** `WorkflowRunResultPreviews` | `apps/server/src/persistence/Migrations.ts:144` (import), `:278` (last registry entry); file `apps/server/src/persistence/Migrations/131_WorkflowRunResultPreviews.ts` (added in `7133374305`, 2026-12-05) |
| `c0eed732` (`v0.1.14` tag) | **130** `CleanMessageSearchIndex` | `git ls-tree v0.1.14 apps/server/src/persistence/Migrations/`; no `131_*` file |

- How the wrapper gets its number: `scripts/build-npm-launcher.ts:49-61` sets `t3code.databaseMigration` to the highest `NNN_*.ts` file at the commit it was built from (written at `:34-46`, `:80-84`).
- I have no local copy of the npm wrapper's `package.json`, so its value is "130 per the plan, not verified locally".
- A wrapper value of 130 is impossible for a build from `d0773a65` and consistent with `c0eed732`.
- **Verdict on "migration level 130":** WRONG for `d0773a65` (131), CORRECT for the commit actually shipped (`c0eed732`).

## 2. "The pinned release" rows that cite T3 source

| Row / claim | Verdict | Citation at `d0773a65` | Correction |
|---|---|---|---|
| Orchestration protocol version 2 | CONFIRMED | `packages/contracts/src/environment.ts:14-17` (`ORCHESTRATION_PROTOCOL_VERSION = 2`, `_TEXT = "2"`, `_QUERY_PARAM = "orchestrationProtocol"`, `_HEADER = "x-t3-orchestration-protocol"`) | none |
| HTTP clients must send `x-t3-orchestration-protocol: 2` | CONFIRMED, IMPRECISE in scope | `packages/contracts/src/environmentHttp.ts:106-110` (required `Schema.Literal("2")` at `:109`), used by all orchestration GETs at `:778,786,794,802,811` | Applies to HTTP only. The WebSocket checks the **query parameter** `?orchestrationProtocol=2` instead: `apps/server/src/ws.ts:899-904`; client side `packages/client-runtime/src/connection/compatibility.ts:48`. Phase 0 step 4 should use the query parameter. |
| Database migration level 130 | WRONG at `d0773a65` | see section 1 | 131 at `d0773a65`; 130 at `c0eed732`/`v0.1.14` |
| macOS arm64 only (`SUPPORTED`) | CONFIRMED | `scripts/npm-launcher/t3.mjs:13`: `["darwin-arm64","linux-arm64","linux-x64","win32-arm64","win32-x64"]`; the check is at `:179-181` | Cite the source path `scripts/npm-launcher/t3.mjs`, which ships as `bin/t3.mjs` |
| A foreground server does not update itself | CONFIRMED | `docs/internals/07_server-updates.md:7-8` ("Foreground CLI processes do not self-update.") | Sentence spans lines 7-8 |
| Wrapper downloads the archive, checks `SHA256SUMS`, unpacks to `<T3CODE_HOME>/runtime/versions/<v>` | CONFIRMED from source | `scripts/npm-launcher/t3.mjs:18-19` (`T3CODE_HOME`, default `~/.t3`), `:79` (archive name), `:83-89` (`SHA256SUMS`), `:185` (`runtime/versions/<version>`) | "7 files" cannot be checked from source |
| npm attestation commit; published checksum `3c81a8…` | not verifiable from source | none | see section 0 for the commit |

## 3. "T3 at the release commit" table

| # | Claim (short) | Verdict | Correct citation at `d0773a65` | Correction |
|---|---|---|---|---|
| 1 | Every page forbids framing | CONFIRMED | `apps/server/src/http.ts:715-719` (`frame-ancestors 'none'`, `X-Frame-Options: DENY`), applied at `:821` and `:858` | Applied to every HTML response from the static handler (`isHtml`). In dev-URL mode loopback requests are redirected to the dev server instead (`http.ts:735-737`). The release build has no dev URL. |
| 2 | No embed or single-thread mode; `/threads/<env>/<thread>` only redirects | CONFIRMED | `apps/web/src/routes/threads.$environmentId.$threadId.tsx:4-9` (`<Navigate to="/$environmentId/$threadId" … replace />`) | `ChatView` does have an `embedded` prop (`apps/web/src/components/ChatView.tsx:480-481,573`). It is only for side chats inside a parent panel (`apps/web/src/components/chat/SideThreadPane.tsx:217`) and no route or URL reaches it. |
| 3 | Sidebar markers and storage key; "no stable marker for the chat header" | **WRONG** (header part) | Sidebar definitions: `apps/web/src/components/ui/sidebar.tsx:260` (`sidebar-wrapper`), `:338,367,406` (`sidebar`); `:146,148` are querySelectors in a focus helper. Storage is read at `sidebar.tsx:133-137` (`getLocalStorageItem(storageKey, Schema.Boolean)`). Key: `apps/web/src/components/AppSidebarLayout.tsx:480` | The chat header has a stable marker: `<header … data-chat-header>` at `apps/web/src/components/ChatView.tsx:3810-3812`, also used as a CSS hook at `apps/web/src/index.css:1525`. It is not rendered when `embedded` (`ChatView.tsx:3809`). The breadcrumb also has `data-slot="workspace-breadcrumb-text"` (`chat/ChatHeader.tsx:307`). The stored value is decoded as a boolean, so the stored text is likely JSON `false`; I did not trace the encoder. |
| 4 | Successful pairing redirects to site root | CONFIRMED, citation IMPRECISE | Success path: `apps/web/src/routes/pair.tsx:48-52` (`router.history.replace("/")`, `flush()`, `window.location.reload()`) | `:23` is the redirect for a user who is already authenticated. The success path also does a full page reload. |
| 5 | CLI has `thread list/start/send/show`, no stop; `start` returns the id after the prompt is submitted | CONFIRMED | `apps/server/src/cli/thread.ts:966` (list), `:1004` (start), `:1092` (send), `:1135` (show), registry `:1199-1207`. `start` calls `t3_thread_launch` with the message and prints `launched.threadId` from the result (`:1061-1086`). | Range is 966-1207. "No stop" is true of the CLI only: the MCP orchestrator toolkit has `t3_thread_interrupt` (`apps/server/src/mcp/toolkits/orchestrator/tools.ts:316`). |
| 6 | CLI starts threads via `/mcp` with a session it mints from the secret store | CONFIRMED | `apps/server/src/cli/thread.ts:266-288` (`issueMcpClientSession` with `access: "full-access"`, revoked on release at `:281`; endpoint `new URL("/mcp", origin)` at `:285`); secret store at `apps/server/src/auth/EnvironmentAuth.ts:47,826,1871-1873` | The CLI needs a live server (`readLiveServerRuntimeState`, `thread.ts:266-269`) |
| 7 | Launch request fields; no per-thread env or MCP field | CONFIRMED, IMPRECISE | `packages/contracts/src/orchestrationV2.ts:4369-4389` | `initialMessage.messageId` is optional (`:4382`). `workspaceStrategy` is **required** (`:4380`), as are `projectId`, `title`, `modelSelection`, `runtimeMode` and `interactionMode`. There is also an optional `creationSource`. No env or MCP field is in the full field list. Result: `{threadId, projection, resumed, sequence?}` (`:4392-4398`). |
| 8 | Launch and dispatch are WS RPCs; thread HTTP is read-only snapshots | CONFIRMED, IMPRECISE | `packages/contracts/src/rpc.ts:2291-2295` (dispatch), `:2427-2431` (launch); method names `orchestration.dispatchCommand` / `orchestration.launchThread` at `orchestrationV2.ts:4299,4317`. HTTP orchestration group: `environmentHttp.ts:775-816`, all five endpoints are `HttpApiEndpoint.get` | True for the REST API only. The HTTP MCP endpoint `/mcp` (`apps/server/src/httpCors.ts:16`, routed at `http.ts:367`) exposes `t3_thread_launch` (`apps/server/src/mcp/toolkits/project/tools.ts:135`), so threads can be launched over HTTP via MCP. |
| 9 | Workspace choices; `root` silently replaced by a managed folder; no workspace follows `defaultThreadEnvMode` | IMPRECISE | Union: `orchestrationV2.ts:858-881`. Replacement: `apps/server/src/orchestration-v2/ThreadLaunchService.ts:1563-1576`. Default mode: `apps/server/src/mcp/toolkits/project/handlers.ts:408-418` | `root` is replaced only when the project is T3's **scratch project**: `folderForThread` returns none otherwise (`apps/server/src/project/ManagedProjectFolders.ts:370-375`). The `defaultThreadEnvMode` fallback applies only to the MCP tool path (outside caller, no workspace). The WS `launchThread` input requires `workspaceStrategy`. |
| 10 | Commands include `thread.stop`, `thread.archive`, `thread.delete`, `run.interrupt`, `message.dispatch`, `runtime-request.respond` | CONFIRMED | Union `orchestrationV2.ts:3441-3989`; literals at `:3443`, `:3502`, `:3523`, `:3843`, `:3755`, `:3893`. `dispatchCommand.input = OrchestrationV2Command` (`:4978-4980`) | Server-only commands such as `run.output.submit` are excluded (`:3992-4000`) |
| 11 | Run statuses (10 values) | CONFIRMED | `orchestrationV2.ts:792-803`, exact list and order: preparing, queued, starting, running, waiting, completed, interrupted, failed, cancelled, rolled_back | none |
| 12 | MCP servers are environment-wide or per project, not per thread | CONFIRMED | `packages/contracts/src/settings.ts:1695` (environment `mcpServers`), `:1304` (project override, merged per name). No `mcpServers` field in `orchestrationV2.ts` (grep: not found) | none |
| 13 | `T3CODE_THREAD_ID` in ACP, Pi and Codex shell policy; **not in the Claude adapter**; MCP propagation unverified | **WRONG** | ACP: `packages/provider-acp/src/server/adapter.ts:1344`. Pi: `packages/provider-pi/src/server/adapter.ts:551`. **Claude:** `apps/server/src/orchestration-v2/Adapters/ClaudeAdapterV2.ts:1888` sets `PortScanner.AGENT_THREAD_ENV` (= `T3CODE_THREAD_ID`, `apps/server/src/preview/PortScanner.ts:81`) in the Claude Code process `env`. **Codex:** `apps/server/src/orchestration-v2/Adapters/CodexAdapterV2.ts:1798-1809` sets both `shell_environment_policy.set.T3CODE_THREAD_ID` and, per thread, `mcp_servers.<name>.env.T3CODE_THREAD_ID` for every stdio MCP server in Codex's own config (names from `config/read`, `:8432-8433`). The plan's `CodexAdapterV2.ts:2140` is only a comment. | The Claude adapter does set it. For Codex, T3 source shows the thread id reaches every stdio MCP server, including ones from the user's `~/.codex`. For Claude it is set in the Claude Code process env; whether Claude Code passes it on to its stdio MCP children is not verifiable from T3 source. Same lines at `c0eed732`. |
| 14 | `t3 auth pairing create`, `t3 auth session issue`, `t3 project add` with no human present | CONFIRMED | `apps/server/src/cli/auth.ts:103` (pairing create → `createPairingLink`, `:117`), `:293` (session issue → `issueSession`, `:308`), `apps/server/src/cli/project.ts:409` | none |

## Summary of corrections

1. **Release commit:** the tag, workflow and binary evidence points to `c0eed732` (`v0.1.14`), not `d0773a65`. Every row verdict holds at both commits.
2. **Migration level:** 131 at `d0773a65`; 130 at `c0eed732`, which matches what shipped.
3. **WebSocket protocol:** it uses the query parameter `orchestrationProtocol=2`, not the header (`apps/server/src/ws.ts:899-904`).
4. **Chat header:** it has a stable marker, `[data-chat-header]` (`apps/web/src/components/ChatView.tsx:3812`).
5. **`T3CODE_THREAD_ID`:** the Claude adapter sets it (`apps/server/src/orchestration-v2/Adapters/ClaudeAdapterV2.ts:1888`). Codex injects it into every stdio MCP server's env per thread (`apps/server/src/orchestration-v2/Adapters/CodexAdapterV2.ts:1803-1809`). This bears directly on G1.
6. **Workspace `root`:** it is replaced only for T3's scratch project. `defaultThreadEnvMode` applies only to the MCP path, because WS launch requires `workspaceStrategy`.
7. **Read-only HTTP:** "HTTP is read-only for threads" excludes the HTTP `/mcp` endpoint, which can launch threads.
