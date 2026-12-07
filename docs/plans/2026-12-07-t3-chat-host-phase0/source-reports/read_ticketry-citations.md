# How the plan's Ticketry citations hold up at HEAD

- **Repository:** `/Users/karthik/merge_conflicts/ticketry-main`
- **Branch:** `feature/t3-chat-host-phase0`
- **Commits compared:** the plan cites `09775ab5`. HEAD is `21a58ef7`.
- **Distance:** `git rev-list --count 09775ab5..HEAD` returned **22**, not 21.
- **Method:** I checked drift with `git diff 09775ab5..HEAD --numstat -- <path>`. Line numbers are from `nl -ba` / `grep -n` at HEAD.
- **Status labels:**
  - CONFIRMED: the code is where the plan says.
  - MOVED: the code now lives in another file or at other lines.
  - CHANGED: the file changed since `09775ab5`.
  - MISSING: the code was not found.
- **Note on unchanged files:** when a cited file is unchanged, the location matches. I still read every claim against the code. Where the claim is wrong even though the location matches, the note says so.

## Section 4, Ticketry table

| Plan cite | Full path at HEAD | Current line | Status | Note |
|---|---|---|---|---|
| `studio/src-tauri/Cargo.toml:137` | `studio/src-tauri/Cargo.toml` | 137 | CONFIRMED | `tauri = "=2.11.5"`, no features. The member crates use `tauri.workspace = true` (`crates/app/ticketry-desktop/Cargo.toml:32`, `crates/execution/ticketry-terminal/Cargo.toml:22`, `crates/surfaces/ticketry-graphql-schema/Cargo.toml:18`, `crates/foundation/tauri-graphql/Cargo.toml:13`). The only extra feature is `["test"]`, and only under `[dev-dependencies]` (`ticketry-desktop/Cargo.toml:64`, `tauri-graphql/Cargo.toml:18`). `unstable` appears nowhere. |
| `studio/src-tauri/capabilities/studio-main.json` | same | 5–6 | CONFIRMED | `"local": true` is at :5 and `"windows": ["main"]` at :6. It is the only file in `capabilities/`. |
| `studio/src-tauri/tauri.conf.json:57` | same | 57 | CONFIRMED | `"minimumSystemVersion": "11.0"`. |
| `studio/release/manifest.v1.json:99` | same | 95–99 | CONFIRMED | There is one target only: `"id": "macos-aarch64"` at :95 (the only `"id":` in the file), `build_architecture: arm64` at :98, and `rust_target` at :99. |
| `studio/src/features/workspace-tabs/types.ts:1-5` | same | 1–5 | CONFIRMED | Closed union of `details \| changes \| doc \| terminal`. `changes` is removed before saving at :58 (`order.filter((identity) => identity.kind !== "changes")`). |
| `…/work_management/workspace_tab_order.rs:51-83` | `studio/src-tauri/crates/worktracking/ticketry-work-management/src/work_management/workspace_tab_order.rs` | 51–83 | CONFIRMED | The `match kind` starts at :51. The unknown-kind refusal is at :83. |
| `studio/src/features/agents/terminal/hooks.ts:37-90` | same | 38–91 | CONFIRMED | `deriveTaskSessions` actually spans :38–91. The file is unchanged, so the original cite was off by one; this is not drift. It derives tabs from `SessionMeta` store entries. |
| `…/ticketry-terminal/src/terminal/launch/runtime.rs:29` | `studio/src-tauri/crates/execution/ticketry-terminal/src/terminal/launch/runtime.rs` | 29 (`materialize_and_create` at 36) | CONFIRMED | `pub trait TerminalLaunchRuntime`. There are two production implementations, both in `ticketry-terminal/src/terminal/lifecycle/work.rs`: `RecoveryTerminalLaunchRuntime` at :125 refuses to create at :156–165, and `InteractiveTerminalLaunchRuntime` at :227 creates the tmux runtime. Both are tmux. All other implementations are in tests. `work.rs` drifted by +5 lines (a working-directory variable near :479). |
| `…/entities/terminals/session.rs:7-10` | `studio/src-tauri/crates/foundation/ticketry-entities/src/terminals/session.rs` | 7–10 | CONFIRMED | `agent_run_id` is the primary key (:7–8). `tmux_session_name: String` is non-null and marked `#[seaography(ignore)]` (:9–10). The table is **`agent_terminal_sessions`** (:5), not `terminal_session` as the plan says. The section 7.3 migration wording should use the real name. |
| `…/ticketry-agent-execution/src/execution/replacement.rs:49-77` | `studio/src-tauri/crates/execution/ticketry-agent-execution/src/execution/replacement.rs` | 49–77 | CONFIRMED | Session rows are cleaned through `TerminalCleanupService` (:59–66). At :77, `handoff::task_sessions` now resolves through a re-export (`handoff.rs:5`) to `live_session_prompt_delivery/mod.rs:122`. |
| `…/graph_run_service/claim.rs:215,232-239` | `studio/src-tauri/crates/execution/ticketry-agent-execution/src/graph_run_service/claim.rs` | 215, 232–239 | CONFIRMED | `!is_satisfied() \|\| has_live_work` is at :215. The retry check (`run.ended_at` plus all session rows terminated and not cleanup-pending) is at :232–239. |
| `…/ticketry-runs/src/persistence/lifecycle.rs:36,203,215` | `studio/src-tauri/crates/worktracking/ticketry-runs/src/persistence/lifecycle.rs` | 36, 203, 215 | CONFIRMED (location); claim inaccurate | See the next paragraph. |
| `…/ticketry-mcp/src/connection_handshake.rs:4-12,113-121` | `studio/src-tauri/crates/surfaces/ticketry-mcp/src/connection_handshake.rs` | 4–12, 113–121 | CONFIRMED | Envelope docs at :4–12, including "never falls back to the global mode". Run mode requires `agent_run_id` (:113–116) and `authenticate_claimed_run` (:117–119). |
| `studio/src/features/agents/terminal/instantConversationLaunch.ts:13-32` | same | 13–34 | CONFIRMED | `attachToRun` at :18, `setActive(bucket, "terminal")` at :31, `focusSession` at :32. |
| `studio/src/app/shell/ticket-workspace/tasks/internal/instantRunTicketNavigation.ts:39-55` | same | 39–55 | CONFIRMED | `attachRun` at :43, `setActive(..., "terminal")` at :51, `focusSession` at :52. `rememberStudioWorkspaceTarget` at :55 records `{ kind: "terminal", agentRunId }`. |
| "Scratch Conversations bypass ticket tab-order saving" (no cite) | `studio/src/features/workspace-tabs/mutations.ts` | 162–168 | not found at cited lines | The plan gives no citation. No code that bypasses saving for scratch conversations specifically was found. Two related facts: tab-order saves refuse a null work item (`mutations.ts:163`), and scratch selection is remembered through `instantRunTicketNavigation.ts:55`. |
| `…/terminal/instant_run_ticket/query.rs:30` | `studio/src-tauri/crates/execution/ticketry-terminal/src/terminal/instant_run_ticket/query.rs` | 30 | CONFIRMED | `.filter(agent_run::Column::EndedAt.is_null())`, plus `Scope.eq("instant")` at :28. |
| `…/ticketry-codex-app-server/src/client.rs:16-19,292-302` | `studio/src-tauri/crates/execution/ticketry-codex-app-server/src/client.rs` | 16–19, 291–304 | CONFIRMED | Restart and health constants are at :16–19. The `spawn` function runs `:291–304` (`kill_on_drop(true)` at :302). |
| `desktop/planner_runtime.rs:12-69` | `studio/src-tauri/crates/app/ticketry-desktop/src/desktop/planner_runtime.rs` | 12–69 | CONFIRMED | `start_planner_service` begins at :12. Install, plus cancel-if-stopping, runs through :69. `stop_planner_service` is at :71. |
| `studio/docs/overhaul-acceptance.md` (case 124) | same | 133 | CHANGED | Case 124 is unchanged at :133. The drift elsewhere does not affect the claim: rows 897, 903 and 904 were reworded and rows 920–921 added. `test:overhaul` is at `studio/package.json:51`. |
| `studio/e2e-desktop/README.md` | same | 6, 11 | CONFIRMED | `bun run --cwd studio test:e2e:desktop` is at :6 and WKWebView at :11. The script is at `studio/package.json:43`. |

### The `lifecycle.rs` claim

The three line numbers are right: `apply_lifecycle_fact` at :36, `apply_terminal_fact` at :203 and `apply_terminal_fact_attributed` at :215. The claim that a run's end is "recorded through `apply_terminal_fact`/`_attributed`, today called only for tmux sessions" is not accurate:

- **Those two functions have no production callers outside `lifecycle.rs`.** Only tests call them (for example `studio/src-tauri/tests/agent_run_lifecycle.rs:534`).
- **Production code records a run's end through the transaction variants instead:**
  - `apply_terminal_fact_in_observed` (:254) is called from `ticketry-terminal/src/terminal/reconciliation/service.rs:192` and `ticketry-terminal/src/terminal/cleanup/journal.rs:187`. Both are tmux-session paths.
  - `apply_terminal_fact_in` (:235) is called from `ticketry-runs/src/persistence/launch_outcome.rs:191,233`. It records `Failed` for any launch that never got a runtime, which is not tied to tmux.

## Section 7.3, call sites

| Plan name | Full path at HEAD | Current line | Status | Note |
|---|---|---|---|---|
| `run_now/launcher.rs` | `studio/src-tauri/crates/execution/ticketry-agent-execution/src/execution/run_now/launcher.rs` | 31 (`TerminalLaunchService` at 4, 16, 20) | CONFIRMED | `TerminalCleanupService::with_tmux(...)` at :31. |
| `reconciliation/service.rs` (agent-execution) | `studio/src-tauri/crates/execution/ticketry-agent-execution/src/execution/reconciliation/service.rs` | 38 (imports at 10, fields at 26–27) | CONFIRMED | Hard-wired `TerminalCleanupService::with_tmux` at :38. |
| `reconciliation/service.rs` (terminal) | `studio/src-tauri/crates/execution/ticketry-terminal/src/terminal/reconciliation/service.rs` | 36–42, 103, 161–178, 192, 238–246 | CONFIRMED | The plan's name is ambiguous: two files match. This one takes `Arc<dyn TerminalLaunchRuntime>` (:36), so it is not hard-wired. It is driven by `session::Model` rows (:103, :161, :168–178, :238–246) and records run ends at :192. |
| `replacement.rs` | `studio/src-tauri/crates/execution/ticketry-agent-execution/src/execution/replacement.rs` | 49–77 | CONFIRMED | See the section 4 row. The session lookup now goes through the `handoff.rs:5` re-export. |
| `handoff.rs` | `studio/src-tauri/crates/execution/ticketry-agent-execution/src/execution/handoff.rs` → tmux logic now in `studio/src-tauri/crates/execution/ticketry-agent-execution/src/execution/live_session_prompt_delivery/mod.rs` | handoff.rs 1–46; mod.rs 7, 9, 28, 73, 87, 122, 157–158 | MOVED | Shrank from 389 to 46 lines in `385c3657` ("isolate admission, prompt delivery and State sections"). The tmux pieces moved to `mod.rs`: `TmuxAdapter` (:7), `TmuxPromptDelivery` (:9, :87), `for_work_item` (:28), `deliver` (:73), `task_sessions` (:122) and `runtime_is_live` via tmux (:157–158). `handoff.rs` keeps thin wrappers (:9–18) and the cwd-gated `live_agent_session_in_directory` (:22–46). Two callers depend on it: `stage_pipeline/agent.rs:78,88` and `execution/launch_delivery.rs:164,180`. `desktop/runs_handoff.rs`, `desktop/workspace_handoff.rs` and `workspace::handoff::gate` are unrelated data-directory gates. |
| merge-preparation launcher | `studio/src-tauri/crates/execution/ticketry-agent-execution/src/execution/merge_preparation_launcher.rs` | 34 (`TerminalLaunchService` at 9, 15, 19) | CONFIRMED | `with_tmux` at :34. The port trait is a separate file, `studio/src-tauri/crates/execution/ticketry-workspace-runtime/src/worktree/changes/merge_preparation/launcher.rs:13` (`MergePreparationLauncher`), with no tmux; it is also unchanged. |
| MCP crate | `studio/src-tauri/crates/surfaces/ticketry-mcp/src/` | `lib.rs:141, 155, 161, 176, 224, 271`; `service.rs:14, 33–34, 50–51, 82–83`; `run_termination.rs:6, 31`; `tool_surface/typed_tool.rs:18, 35–36` | CONFIRMED | `TmuxCleanupRuntime` is hard-wired at `lib.rs:141` and :161. The other lines hold `TerminalCleanupService` / `TerminalLaunchService`. The crate has no changes since `09775ab5`. |
| `agent_run` entity | `studio/src-tauri/crates/foundation/ticketry-entities/src/runs/agent_run.rs` | n/a | CONFIRMED | Unchanged. |
| launch material entity | `studio/src-tauri/crates/foundation/ticketry-entities/src/terminals/launch_material.rs` | n/a | CONFIRMED | Unchanged. |
| launch decision | `studio/src-tauri/crates/worktracking/ticketry-work-management/src/work_management/launch_policy/types.rs` | 54 | CONFIRMED | `pub struct LaunchPolicyDecision`. Unchanged. |

### tmux hard-wiring the 7.3 list does not name

None of these files changed since `09775ab5`.

- `studio/src-tauri/crates/execution/ticketry-agent-execution/src/graph_run_service/pipeline.rs:63` and `:98`: `with_tmux`.
- `studio/src-tauri/crates/app/ticketry-desktop/src/desktop/commands.rs:64`: `with_tmux`.
- `studio/src-tauri/crates/app/ticketry-desktop/src/desktop/rust_runtime_launch.rs:124`: `TmuxCleanupRuntime::default()`.
- `studio/src-tauri/crates/surfaces/ticketry-graphql-schema/src/query_root.rs:357`: `with_tmux`.
- `studio/src-tauri/crates/execution/ticketry-terminal/src/temporary_profile/journal.rs:149`: `with_tmux`.
- `studio/src-tauri/crates/app/ticketry-dev-tools/src/bin/ticketry_graphql_adapter/recovery.rs:38`: `TmuxCleanupRuntime::default()`, in the development adapter.
- The definitions are at `ticketry-terminal/src/terminal/cleanup/service.rs:62–63` (`with_tmux`) and `cleanup/runtime.rs:91, 113` (`TmuxCleanupRuntime`).

## Section 7.5, files

| Plan item | Full path at HEAD | Current line | Status | Note |
|---|---|---|---|---|
| `instantConversationLaunch.ts` | `studio/src/features/agents/terminal/instantConversationLaunch.ts` | 13–34 | CONFIRMED | Terminal-only launch path. Unchanged. |
| `instantRunTicketNavigation.ts` | `studio/src/app/shell/ticket-workspace/tasks/internal/instantRunTicketNavigation.ts` | 37–56 | CONFIRMED | Terminal-only selection path. The remembered target is terminal-typed (:55). Unchanged. |
| TypeScript tab union | `studio/src/features/workspace-tabs/types.ts` | 1–5, 58 | CONFIRMED | Unchanged. |
| Rust tab-order validation | `studio/src-tauri/crates/worktracking/ticketry-work-management/src/work_management/workspace_tab_order.rs` | 51–83 (parse), 152–172 (`validate_ownership`), 226–235 (owner lookup) | CONFIRMED | Terminal tabs **already** check ownership against `agent_run` (`Id` → `IssueId`, :226–235), not against session rows. A `chat` kind can reuse this. The related files `work_item/views/update/tab_order.rs` and `workspace_tab_order_migration.rs` are unchanged. |
| Tab-order save (scratch) | `studio/src/features/workspace-tabs/mutations.ts` | 162–168 | CONFIRMED | `workItemId === null` returns false, so nothing is saved. Unchanged. |
| Active Conversation query | `studio/src-tauri/crates/execution/ticketry-terminal/src/terminal/instant_run_ticket/query.rs` | 30 | CONFIRMED | `EndedAt.is_null()`. Unchanged. |
| Conversation composer / Settings default host | not named by the plan | n/a | not found | The plan names no file, so there was nothing to check. |

## Drift the plan does not cite but that bears on it

- **The run's working directory is now recorded at launch.**
  - `studio/src-tauri/crates/execution/ticketry-terminal/src/terminal/launch/service.rs:305–326` resolves the working directory for Task and Automation launches. It is stored into `RunSnapshot.cwd` (`launch/material.rs`, +4 lines), so it lands in `agent_run.cwd`.
  - `handoff.rs:22–46` continues a live run only when `agent_run.cwd` (:30–33) matches the destination checkout. Otherwise it returns `None` and the caller makes a fresh launch.
  - Consequence: a `t3_thread` host that does not record `cwd` will always fall back to a fresh launch at handoff.
- **The new prompt-delivery module is the real seam for "deliver a follow-up message."** It is `studio/src-tauri/crates/execution/ticketry-agent-execution/src/execution/live_session_prompt_delivery/mod.rs`, with `for_work_item`/`for_agent_run`/`task_sessions` filtering `session` rows on `Scope.eq("task")` (:28, :58–65, :122–136). In section 7.3 it should replace `handoff.rs`.
