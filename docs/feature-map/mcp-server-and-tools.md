# MCP server and tools

Ticketry exposes local work-management tools to providers through a packaged stdio bridge and an owned data-directory socket.

Surfaces: browser, desktop, manual
Editions: pocock, core

## Sub-features

- `mcp-map-socket-ownership`: Bind the private MCP socket only while owning its data directory.
- `mcp-map-provider-bridge`: Connect provider stdio to the in-process socket through the packaged hook executable.
- `mcp-map-global-authority`: Use the installed user-level server across projects without run authority.
- `mcp-map-global-registration`: Enable or retry user-level Claude/Codex installation through the shared registrar after accepted setup.
- `mcp-map-global-connection-validation`: Initialize each provider's configured stdio connection and verify a bounded heartbeat after accepted installation or an explicit Settings check.
- `mcp-map-run-authority`: Keep Ticketry-launched agents inside persistent run grants and project scope.
- `mcp-map-work-item-tools`: Read and edit work items, hierarchy, blockers, tags and attachments.
- `mcp-map-workflow-tools`: Discover workflow policy and perform revision-guarded policy edits and agent-origin state moves.
- `mcp-map-sprint-tools` (core): Discover open sprints and goals, assign work and publish scoped suggestions.
- `mcp-map-launch-tools`: Launch eligible work through the default-agent and Run Now tools with structured refusal.
- `mcp-map-run-termination`: Stop only the caller's authorized run without changing its ticket.
- `mcp-map-state-readback`: Prove a move from its structured result and authoritative task readback.

## How to get to it

A Ticketry-launched provider receives a `ticketry` MCP stdio configuration whose
command is the absolute packaged `ticketry-hook` path and whose arguments are
`mcp --data-dir <absolute-directory> --agent-run-id <run-id>`. The provider forwards
`TICKETRY_MCP_AUTHORIZATION`; the agent invokes tools through its MCP client,
not through a settings button or keyboard action.

After the user accepts the setup offered during first-run onboarding or
[Settings → Global MCP](settings.md), installed
packaged Ticketry registers a user-level global server for Claude Code and Codex,
immediately and again as repair on every later start:
`ticketry-hook mcp --data-dir <absolute-directory> --global`. An undecided or
skipped installation writes neither file (CODING-2892; see
[Onboarding](onboarding.md)). Plain CLI
sessions can connect from any local folder. Manual registration uses that same
command in provider configuration; running the command itself does not edit
configuration. See the [socket plan](../plans/CODING-1550-mcp-socket-spec.md),
[global MCP plan](../plans/CODING-2533-global-mcp-spec.md) and
[Work Management context](../../studio/src-tauri/crates/worktracking/ticketry-work-management/src/work_management/CONTEXT.md).

Settings **Global MCP** offers **Set up global MCP** after a skip and **Retry
global MCP setup** once accepted. It persists the same host decision as
onboarding, awaits the shared installation capability and reports each provider
separately. The explicit action can rerun registration after the automatic
startup guard was consumed. The Settings UI/GraphQL journey belongs to
[Settings](settings.md); configuration writes require packaged product-data
execution and remain outside browser proof.

## Prerequisites

`@case-mcp-global-reads` leaves its second project unprovisioned and verifies each edition's product defaults: Module-only in core and the reviewed catalogue in Pocock.

Browser cases needing task/workflow state explicitly provision their disposable catalogue through `ensureWorkflowFixture` in `studio/e2e/workflow-fixture.ts`, using public generated workflow writes. Core product defaults remain Module-only with no workflow states; empty-catalogue cases omit this fixture.

The target Ticketry instance must be running, own the selected data directory
and have finished reconciliation. Calls use that directory's `mcp.sock`; there
is no MCP TCP port. Use the index's isolated desktop profile for test writes.
Run mode additionally needs an existing granted run and nonempty launch
authorization. Global mode requires no secret and cannot be combined with a run
ID. Launch tools also require eligible work, module ancestry, configured launch
policy, provider and folder/trust prerequisites; see [Agent launch](agent-launch.md).

## Expected behavior

- External task edits converge into the open UI without a reload. Fact-driven
  task and module reads bypass in-flight query deduplication, so a request
  started before the MCP commit cannot satisfy the authoritative refresh.
- The socket service refuses another directory's ownership guard, leaves a
  non-socket collision intact, reclaims a stale socket and removes only its own
  socket on shutdown. `mcp_ping` checks transport/tool execution without a
  work-item write. Source: socket service and its tests below.
- Global reads cover all projects; run reads and writes resolve through the
  caller's project/grants. Missing run authorization fails rather than falling
  back to global. An offline bridge returns `service_unavailable`; reconnect
  restores initialization, but interrupted requests are not automatically
  replayed. Registration remains on quit; reconnect through the provider's MCP
  controls (Claude `/mcp`) after restarting Ticketry.
- Registration reports `registered`, `updated`, `unchanged`, `skipped` or
  `failed` separately for Claude Code and Codex. Settings displays immediate
  progress and actionable retry guidance. Partial failure leaves accepted
  intent and the other result intact. Explicit retry uses the same writers as
  startup, preserves foreign entries and unrelated settings, and rechecks
  acceptance and product-data exclusions each time. Development instances
  report `development_instance` without touching provider configuration.
  Registration results remain separate from live connection outcomes.
- Accepted installation/repair validates each provider's actual resolved user-level
  `ticketry` command, arguments and supported settings once the listener is ready.
  Initialization precedes `mcp_ping`, whose verified response is
  `status=ok/server=ticketry`. Checking, connected, failed and skipped are separate
  per-provider states. **Check global MCP connections** in Settings reruns the
  bounded probe without rewriting files. Unsupported configuration, missing
  providers/configuration, refused registration, executable failure, offline
  listener, timeout and invalid replies give safe recovery guidance; every probe
  cleans up. A successful sibling stays visible when one provider fails. Neither
  readiness nor run-scoped/global authority changes. Development/override
  instances skip provider probing as well as registration.
- `list_projects`, `list_modules`, `list_issue_types`, `list_tasks`,
  `get_task_details`, `get_task_scope_context` and `get_dependency_graph` provide
  factual reads. Create/update, description, tag, hierarchy, blocker, finding
  and attachment tools delegate to Work Management operations; the
  [live tool catalog](../../studio/src-tauri/crates/surfaces/ticketry-mcp/src/tool_surface.rs)
  composes typed capability definitions whose parameter types own their input shapes. Description appends publish a
  `work_item.changed` fact as ordinary edits do, so an open ticket converges
  without a reload.
- `get_issue_type_workflow_settings` returns the start state, transition
  permissions, launch bindings, auto-start and revision. Workflow edits require
  that revision. `update_task_status` identifies every move as agent-origin and
  returns `ok: false` plus the gate's structured reason when refused, including
  `human_only_transition`; global authority obeys the same permissions. When the
  desktop lends its Board Workflow sender, an admitted move can wait for the
  owning Mac to confirm a Workflow chat action through the same path as
  GraphQL. [Board sharing](board-sharing.md)
- The tool list depends on the compiled edition. The typed composition in
  `ticketry-mcp/src/tool_surface.rs` tags each edition-gated tool with its
  `EditionCapability` (`.requires(...)`). `published_tools()` and
  `allowed_provider_operations()` filter that list through `ticketry-edition`,
  so global connections and run grants list exactly the same tools, in order.
  Pocock publishes 33 tools. Core publishes 38: Pocock's tools plus
  `get_sprint_goals`, `list_sprints`, `suggest_sprint_story`, `complete_pipeline_step` and `retry_stage_pipeline_step`. In Pocock,
  calling a withheld tool fails as an unknown tool. `create_task`,
  `create_sub_task` and `update_task` publish the `sprint` argument and its
  wording only in core. Pocock refuses a supplied `sprint` with `ok: false`,
  code `edition_capability_unavailable` and field `sprint`, and writes nothing.
  `execute_dependency_graph` describes and arms a serial campaign in Pocock. In
  core it keeps the parallel campaign (`ParallelSubtreeRuns`). Callers never
  choose the mode.
- In core, `list_sprints` returns planned/active sprints in sequence order;
  `get_sprint_goals` supplies goal identities. Create/update sprint selection
  distinguishes omitted, null and a selector; a sprint update is an exclusive
  patch. `suggest_sprint_story` publishes suggestions for the bound suggestion
  run without assigning a Story. Follow [Sprint lifecycle](sprint-lifecycle-and-goals.md)
  and [Suggestion review](suggestion-review.md) for product behavior.
- Launch tools return durable launch identities or structured refusal. Graph
  execution and reset are described in [Dependency-graph runs](dependency-graph-runs.md).
  `terminate_current_run` stops the bound run without changing or archiving its
  ticket; global callers are refused. A committed handoff returns
  `continued_by_handoff` and keeps the run alive for the queued destination.
  Disconnecting the MCP client alone is not a run cancellation.
- A chat-hosted ticket run (`host = 't3_thread'`) ends through
  `end_chat_run`; after the response grace the chat host's
  `end_and_confirm` interrupts the thread. The desktop and the development
  adapter lend MCP `ComposedCommandRuntime::terminal_launch_service()`, which
  shares the slot the chat host is installed into later. With no host in the
  slot, or a host that is not Ready, the end still stands, a log line says
  which, and the chat host's watcher cleans the thread up.
- A run's first authenticated handshake records its time and the bridge's
  folder (`mcp_handshake_at`, `mcp_handshake_cwd`). When a ticket chat's
  first T3 run ends with no handshake, the chat host's watcher marks the run
  `ticketry_mcp_unreached` and pending (`t3_first_turn_pending_at`, internal).
  While pending it checks again on every poll: a lifecycle change that
  cleared the reason gets it back, a later handshake from the worktree clears
  it (with its lifecycle event), and one from another folder ends the run
  with `chat_folder_mismatch`. Either outcome clears the marker.

## Verifying it

`overhaul-920` in `studio/src/test/overhaulFactReadFreshnessAcceptance.test.tsx`
holds old task and module responses while an external fact starts fresh reads,
then verifies late old responses cannot replace the updated cached title.
The browser case `mcp-task-edit-and-move` checks durable public readback and
visible title, description and workflow convergence through the real MCP socket.

Use `mcp_ping`, then read the target with `get_task_details(id_or_key)` and its
type's `get_issue_type_workflow_settings(type_id)`. Make an allowed
`update_task_status(project_id, task_id, status_name)` call, inspect structured
`ok` and any `code/detail/from/to`, and read `get_task_details` again to confirm
the returned `state_id`. Resolve that identity against policy/catalog state;
the requested name or a successful JSON-RPC envelope alone proves no move.
For a rejected human-only move, verify the task retains its previous state.
After reconnect/restart, read again before retrying an interrupted write.

| Existing coverage | Narrow command | Proof limit |
| --- | --- | --- |
| `studio/src-tauri/crates/surfaces/ticketry-mcp/src/tests.rs`: owned/private socket, collisions, scoped reads, handshake, restart authority and readiness | `cargo test --manifest-path studio/src-tauri/Cargo.toml -p ticketry-mcp --lib` | Real socket/service fixtures; no installed provider. |
| `studio/src-tauri/crates/surfaces/ticketry-mcp/src/edition_tests.rs`: exact ordered global and run tool lists, `sprint` argument withheld and refused | `cargo test --manifest-path studio/src-tauri/Cargo.toml -p ticketry-mcp --lib edition_tests` and the same with `--features ticketry-edition/edition-core` | Real socket/service fixture; each run proves only the compiled edition. |
| `studio/src-tauri/tests/mcp_graph_run_mode.rs`: `execute_dependency_graph` arms a serial Graph Run in Pocock and a parallel one in core | `cargo test --manifest-path studio/src-tauri/Cargo.toml --test terminal mcp_graph_run_mode::` and the same with `--features edition-core` | Execution harness with an injected terminal runtime. |
| `studio/src-tauri/crates/app/ticketry-hook/tests/it/cli.rs`: incompatible modes and no run-to-global fallback | `cargo test --manifest-path studio/src-tauri/Cargo.toml -p ticketry-hook --test it cli::` | Helper process/CLI seam. |
| `studio/src-tauri/crates/app/ticketry-hook/tests/it/mcp_global_runtime.rs`: cross-project reads, human-only refusal with state readback, run-termination refusal and offline recovery | `cargo test --manifest-path studio/src-tauri/Cargo.toml -p ticketry-hook --test it mcp_global_runtime::` | Real bridge/listener plus temporary database; no provider configuration discovery. |
| `studio/src-tauri/tests/mcp_acceptance.rs`: CRUD, hierarchy, workflow, blockers and ordered stage skills | `cargo test --manifest-path studio/src-tauri/Cargo.toml --test mcp_acceptance mcp_mutations_cover_crud_hierarchy_workflow_and_blockers_through_rust_commands` and `cargo test --manifest-path studio/src-tauri/Cargo.toml --test mcp_acceptance mcp_stage_skills_use_the_workflow_list_contract` | Rust command/socket fixture coverage. |
| `studio/src-tauri/tests/mcp_acceptance/sprint_assignment.rs` and `studio/src-tauri/tests/mcp_acceptance/sprint_discovery.rs`: selector assignment, refusal and discovery | `cargo test --manifest-path studio/src-tauri/Cargo.toml --test mcp_acceptance sprint_assignment` and `cargo test --manifest-path studio/src-tauri/Cargo.toml --test mcp_acceptance sprint_discovery` | Temporary database and granted-run fixtures. The sprint suites return early unless the build is core, so run them with `--features edition-core`. |
| `studio/src-tauri/tests/mcp_acceptance/termination.rs`: reply-before-stop, restart, handoff and ticket preservation | `cargo test --manifest-path studio/src-tauri/Cargo.toml --test mcp_acceptance termination` | Injected terminal/process runtime; response is not independent installed-process termination proof. |
| `studio/src-tauri/tests/mcp_acceptance/chat_termination.rs` and `studio/src-tauri/crates/surfaces/ticketry-mcp/src/tests/connection_handshake_record.rs`: `terminate_current_run` on a chat-hosted run ends it once, answers `already_terminated` again and asks the chat host to confirm cleanup; a run's first handshake records its time and canonical cwd | `cargo test --manifest-path studio/src-tauri/Cargo.toml --test mcp_acceptance chat_termination` and `cargo test --manifest-path studio/src-tauri/Cargo.toml -p ticketry-mcp --lib connection_handshake_record` | A fake run host stands in for the chat host; no T3. |
| `studio/src-tauri/tests/mcp_acceptance/termination_siblings.rs`, `chat_termination.rs` and `run_now_beside_live_run.rs`: `terminate_current_run` on the Workflow chat (terminal or chat host) leaves the ticket's Added runs live; global `run_now` beside a live Workflow chat adds an Added chat and ends nothing (ADR 0016) | `cargo test --manifest-path studio/src-tauri/Cargo.toml --test mcp_acceptance termination_siblings`, `cargo test --manifest-path studio/src-tauri/Cargo.toml --test mcp_acceptance chat_termination` and `cargo test --manifest-path studio/src-tauri/Cargo.toml --test mcp_acceptance run_now_beside_live_run` | Injected terminal runtime and a fake chat host; no T3. |
| `studio/src-tauri/crates/surfaces/ticketry-graphql-schema/tests/it/terminal_launch_composition.rs`: the launch service the desktop and the development adapter lend MCP sees a chat host installed after startup | `cargo test --manifest-path studio/src-tauri/Cargo.toml -p ticketry-graphql-schema --test it terminal_launch_composition::` | Adopted temporary store; the terminal run host stands in for a chat host. |
| `studio/src-tauri/crates/execution/ticketry-chat-host/src/first_turn_check_tests.rs` and `watcher_first_turn_tests.rs`: an unreached first turn marks the run pending, the reason survives the next turn, a late handshake from the worktree clears it with an event, one from another folder ends the run, and a recorded handshake is never marked unreached | `cargo test --manifest-path studio/src-tauri/Cargo.toml -p ticketry-chat-host --lib first_turn` | Fixture store and a fake T3 endpoint; no T3. |
| `studio/src-tauri/tests/chat_host_g1_live.rs` (opt-in, `#[ignore]`): Phase 3's G1 gate. Two ticket runs at once on the pinned T3 sidecar each act through their own `ticketry-r<n>` server (F1), a sidecar restart keeps names and servers (F2), terminate is idempotent (F3), agent and human-only edges (F4), an ended run's thread cannot write (F5), the handshake cwd is the worktree (F6) and a scratch global `ticketry` answers only reads (F7) | `TICKETRY_T3_LIVE_EXECUTABLE=… TICKETRY_T3_LIVE_DATA_DIR=… TICKETRY_T3_LIVE_PORT=47337 TICKETRY_G1_HOOK=… TICKETRY_G1_T3_BINARY=… TICKETRY_G1_PROVIDER=claude\|codex cargo test --manifest-path studio/src-tauri/Cargo.toml --test chat_host_g1_live g1_gate -- --ignored --nocapture` | Real T3, real providers and paid turns; never in CI. Results: [g1-results.md](../plans/2026-12-07-t3-chat-host-phase0/g1-results.md). A Codex round restores `~/.codex/config.toml` byte for byte when it ends, a panic included (`chat_host_g1_live/provider_home.rs`); provider transcripts still land under `~/.claude/projects` and `~/.codex/sessions`. |
| `studio/scripts/desktop-agent-acceptance.mjs` and `studio/scripts/desktop-acceptance-provider.mjs` | `bun run --cwd studio test:e2e:desktop` | Authored macOS desktop path with disposable Codex-compatible provider, packaged bridge, occupied former ports, visible `state-picker` moves Implement → Review → Done, reload and desktop application restart. Stale setup is described below; no paid provider. |

The [desktop harness](../../studio/e2e-desktop/README.md) checks the provider's
nonempty launch authority and matching data directory and records
`provider-mcp.log`. UI state and persisted reload/restart are additional proof.
This is authored coverage, not current passing desktop proof: the harness
still clicks **+ Add Module**, while current setup uses the footer Module
Manager's **New module** form. It inherits the source-confirmed module-creation
setup drift described in [Onboarding gotchas](onboarding.md#gotchas), which must
be migrated before this scenario can establish current desktop MCP behavior.
Provider registration file tests live in
`studio/src-tauri/crates/foundation/ticketry-provider/tests/it/claude_global_mcp.rs`
and `studio/src-tauri/crates/foundation/ticketry-provider/tests/it/codex_global_mcp.rs`;
run them with `cargo test --manifest-path studio/src-tauri/Cargo.toml -p ticketry-provider --test it claude_global_mcp::`
or `cargo test --manifest-path studio/src-tauri/Cargo.toml -p ticketry-provider --test it codex_global_mcp::`.
The setup gate is proven by
`studio/src-tauri/crates/app/ticketry-desktop/src/desktop/global_mcp_registration_tests.rs`
(CODING-2892 A4–A6: undecided and skipped starts leave both temporary provider
files byte-identical with reason `setup_not_accepted` and keep the start
available for a later acceptance; development exclusions win over acceptance) and
`studio/src-tauri/tests/global_mcp_setup_settings_graphql.rs` (A1–A3: the
persisted decision desktop startup reads). Run
`cargo test --manifest-path studio/src-tauri/Cargo.toml -p ticketry-desktop global_mcp_registration`
and `cargo test --manifest-path studio/src-tauri/Cargo.toml -p ticketry --test it global_mcp_setup_settings_graphql::`.
These cover configuration writes, not live CLI discovery. Installed global
checks are separately recorded in the [release evidence](../plans/CODING-2684-global-mcp-release-evidence.md).
CODING-2893's
`studio/src-tauri/crates/app/ticketry-desktop/src/desktop/global_mcp_installation_tests.rs`
covers explicit installation after startup, repeat unchanged registration,
partial provider failure/retry, foreign-entry preservation and development
exclusions. Settings' numbered runtime-boundary
acceptance is `studio/src/test/overhaulGlobalMcpSetupSettingsAcceptance.test.tsx`;
its browser feature cases prove real persisted skipped → accepted intent,
network-boundary read/save recovery and development skip feedback in
`studio/e2e/features/settings.spec.ts`. Those browser cases neither write real
provider configuration nor prove installed CLI connectivity.
CODING-2895's browser **Check global MCP connections** case in
`studio/e2e/features/settings.spec.ts` proves keyboard entry, real development
exclusion feedback for each provider and rerun after reload with accepted intent
unchanged. The MCP suite's `@case-mcp-bridge-authority-modes` now verifies the
heartbeat through an initialized real packaged stdio bridge; its supplied
command/arguments are fixture launch evidence, not installed provider configuration
discovery. Numbered Settings acceptance covers transient checking, mixed outcomes
and rerun at the runtime boundary. The configured connection transport tests are
separate from these browser/UI proofs and from historical manual CLI evidence.
The public configured-provider transport tests are
`studio/src-tauri/crates/foundation/ticketry-provider/tests/global_mcp_validation.rs`
(`cargo test --manifest-path studio/src-tauri/Cargo.toml -p ticketry-provider --test global_mcp_validation`).
They use temporary configuration and real disposable stdio processes, verifying
configured commands/settings, initialization, heartbeat identity, bounded
failures and process cleanup. Desktop installation/rerun orchestration is in
`studio/src-tauri/crates/app/ticketry-desktop/src/desktop/global_mcp_connection_tests.rs`;
run `cargo test --manifest-path studio/src-tauri/Cargo.toml -p ticketry-desktop global_mcp_ --lib`.
These fixtures do not establish connectivity through an installed provider CLI.
This map adds no live walkthrough; paid-provider tool execution and a complete
desktop journey for every tool family remain uncovered here.

## End-to-end suite

Suite: studio/e2e/features/mcp-server-and-tools.spec.ts

| Sub-feature | Success | Cancel | Error | Empty | Entry points | Persistence |
| --- | --- | --- | --- | --- | --- | --- |
| `mcp-map-socket-ownership` | @case-mcp-socket-ping | n/a: binding the socket is automatic and has no cancel step | @case-mcp-socket-handshake-refusals | @case-mcp-socket-ping | @case-mcp-socket-ping @case-mcp-bridge-authority-modes | desktop-only: reclaiming a stale socket and removing it on shutdown need a restart of the owning instance, which the browser suite cannot do; `ticketry-mcp` socket tests and the desktop harness restart cover it |
| `mcp-map-provider-bridge` | @case-mcp-provider-run-scope | @case-mcp-provider-run-scope | @case-mcp-bridge-authority-modes | @case-mcp-provider-run-scope | @case-mcp-provider-run-scope @case-mcp-bridge-authority-modes | @case-mcp-provider-run-scope |
| `mcp-map-global-authority` | @case-mcp-global-reads | n/a: a global call is one request and reply with no cancel step | @case-mcp-launch-refusals | @case-mcp-global-reads | @case-mcp-global-reads @case-mcp-bridge-authority-modes | @case-mcp-root-story-stream @case-mcp-task-edit-and-move |
| `mcp-map-global-registration` | desktop-only: Registered/updated/unchanged require packaged product-data execution; Rust temporary-provider-file tests exercise the shared installer. | n/a: An explicit installation attempt commits or reports a refusal and has no cancel step. | desktop-only: Provider locks, foreign entries and partial failure/retry use the desktop installer and temporary provider configuration fixtures. | desktop-only: Absent providers/configuration are registrar fixtures; browser development always skips registration. | desktop-only: Onboarding acceptance and Settings install/retry invoke the packaged desktop seam; browser intent paths are mapped in Settings. | desktop-only: Provider files and accepted-start repair require the desktop installation seam; GraphQL intent reload is mapped in Settings. |
| `mcp-map-global-connection-validation` | @case-mcp-bridge-authority-modes | n/a: A bounded heartbeat probe has no cancel step. | desktop-only: Configured connection refusal, offline listener, timeout and invalid replies use real-stdio probe fixtures. | desktop-only: Missing provider/configuration and development exclusions use desktop probe fixtures; browser Settings exclusion is mapped in Settings. | desktop-only: Accepted installation and Settings check resolve provider configuration in the installed app; the browser suite proves only the initialized bridge heartbeat. | n/a: Connection outcomes are transient checks; accepted intent persistence is mapped in Settings and Onboarding. |
| `mcp-map-run-authority` | @case-mcp-provider-run-scope | n/a: a run grant has no cancel step; stopping the run is `mcp-map-run-termination` | @case-mcp-provider-run-scope @case-mcp-socket-handshake-refusals @case-mcp-bridge-authority-modes | @case-mcp-provider-run-scope | @case-mcp-provider-run-scope | @case-mcp-provider-run-scope |
| `mcp-map-work-item-tools` | @case-mcp-attachment-renders @case-mcp-task-edit-and-move @case-mcp-description-append @case-mcp-root-story-stream @case-mcp-subtask-reparent @case-mcp-blocker-edge @case-mcp-tags-and-dependencies @case-mcp-global-reads | n/a: each tool call commits or refuses atomically, with no cancel step | @case-mcp-attachment-missing @case-mcp-subtask-reparent @case-mcp-blocker-edge @case-mcp-tags-and-dependencies | @case-mcp-global-reads | @case-mcp-global-reads @case-mcp-task-edit-and-move @case-mcp-description-append @case-mcp-root-story-stream @case-mcp-subtask-reparent @case-mcp-blocker-edge @case-mcp-tags-and-dependencies @case-mcp-attachment-renders | @case-mcp-attachment-renders @case-mcp-task-edit-and-move @case-mcp-description-append @case-mcp-root-story-stream @case-mcp-subtask-reparent @case-mcp-blocker-edge @case-mcp-tags-and-dependencies |
| `mcp-map-workflow-tools` | @case-mcp-workflow-policy @case-mcp-task-edit-and-move | n/a: a policy edit or move commits or refuses atomically | @case-mcp-workflow-policy @case-mcp-human-only-edge | @case-mcp-workflow-policy | @case-mcp-workflow-policy @case-mcp-task-edit-and-move | @case-mcp-workflow-policy @case-mcp-human-only-edge |
| `mcp-map-sprint-tools` | @case-mcp-sprint-assignment @case-mcp-provider-sprint-scope | n/a: sprint reads and selector writes have no cancel step | @case-mcp-sprint-assignment @case-mcp-provider-sprint-scope | @case-mcp-sprint-assignment | @case-mcp-sprint-assignment @case-mcp-provider-sprint-scope | @case-mcp-sprint-assignment |
| `mcp-map-launch-tools` | @case-mcp-default-agent-launch @case-mcp-run-now | n/a: a launch request has no cancel step; stopping the run is `mcp-map-run-termination` | @case-mcp-launch-refusals | n/a: every launch names exactly one target | @case-mcp-default-agent-launch @case-mcp-run-now | @case-mcp-default-agent-launch @case-mcp-run-now |
| `mcp-map-run-termination` | @case-mcp-provider-terminates-own-run | n/a: a termination request has no cancel step | @case-mcp-launch-refusals | n/a: termination always targets the caller's bound run | @case-mcp-provider-terminates-own-run | @case-mcp-provider-terminates-own-run |
| `mcp-map-state-readback` | @case-mcp-state-readback | n/a: a move commits or refuses atomically | @case-mcp-state-readback @case-mcp-human-only-edge | @case-mcp-state-readback | @case-mcp-state-readback | @case-mcp-state-readback |

Every case calls the isolated profile's socket through
`studio/scripts/mcp-socket-client.mjs` (`callSocketMcpTool`, global authority) or
drives the packaged `ticketry-hook mcp` bridge. Run-authority cases launch the
disposable Codex-compatible provider through **Run <stage>**. Its `startCalls`
control makes run-scoped calls while the provider is still live, then closes the
bridge. No case uses the developer's socket or data directory. The eight
convergence cases migrated from the retired web-app browser spec keep their exact titles and assertions. Case isolation
exposed order dependencies in three of them, so each now sets up its own
preconditions. The missing-attachment case first attaches the real file whose
single row it guards. The rendering case's link assertion is the one deliberate
departure: Attachments on every Mac (CDN-3685, "where the bytes are kept stays
a per-Mac fact") made a registered attachment link resolve by its identity
(`/documents/attachments/<id>`, see [Ticket details](ticket-details.md)), not a
stored file path, so the case downloads the link and checks the file name and
bytes. The append case waits until the human save is readable
through MCP before appending. Its live-convergence assertion exposed
CODING-2912: `append_task_description` committed without publishing a
work-item fact, so an open ticket never refetched. The append now records an
`updated` fact with the revision it wrote, like every other WorkItem edit. The
regression test is `tests/work_management_status_facts.rs`,
**appending_to_a_description_publishes_the_version_it_wrote** (`cargo test
--manifest-path studio/src-tauri/Cargo.toml --test it work_management_status_facts::`). The human-only case waits for each manual move to
show in `status-row` before reopening the state picker. The
review-finding tools are proven by the [Review findings](review-findings.md) suite,
and `execute_dependency_graph` by [Dependency-graph runs](dependency-graph-runs.md).

Sprint planning UI, including the Stories-list Sprint scope filter, ships only
in the Core edition (`config/editions.json`, `sprintPlanning`), so
`mcp-map-sprint-tools` is a `(core)` sub-feature and `@case-mcp-sprint-assignment`
carries `@edition-core`: a Pocock feature run skips it and a
`TICKETRY_EDITION=core` run includes it. The case proves membership through
public GraphQL `sprint_id` read-back around reloads rather than through that
filter. Since CODING-2859, Pocock also withholds the MCP sprint tools and the
`sprint` argument. The run-scoped sprint goal and suggestion calls therefore
live in `@case-mcp-provider-sprint-scope`, which carries `@edition-core`.
`@case-mcp-provider-run-scope` makes no sprint calls and runs in both editions.
`suggest_sprint_story` succeeds only for the sprint's current suggestion run.
Typed suggestion execution carries no interactive MCP credentials, so the
browser suite proves its `run_not_current` refusal and leaves published
suggestions to [Suggestion review](suggestion-review.md).

CODING-2869 is fixed. The GraphQL adapter used to start MCP without a
terminal launcher, so `launch_default_coding_agent` returned
`terminal_launch_unavailable` and `run_now` returned `run_now_unavailable`.
The refused launch had already recorded its policy decision, which execution
reconciliation delivered about seven seconds later. The adapter now gives MCP
the same `TerminalLaunchService` its GraphQL launches use. Any runtime without a
launcher refuses before policy resolution, so a refusal records nothing. The
regression test is `studio/src-tauri/crates/surfaces/ticketry-mcp/src/tests.rs`,
**a_launch_without_a_terminal_launcher_refuses_before_any_launch_policy_work**
(`cargo test --manifest-path studio/src-tauri/Cargo.toml -p ticketry-mcp --lib`).
`@case-mcp-launch-refusals` checks that a policy-refused launch still has no
run after the reconciliation window. Wiring the launcher exposed a second defect:
MCP `run_now` overflowed a Tokio worker stack and aborted the adapter, because
the Run Now future was inlined into tool dispatch. `launch_tools.rs` now boxes
the Run Now and dependency-graph launch futures, as `service.rs` already does
for dispatch. `@case-mcp-run-now` is its regression proof. `continued_by_handoff` and restart behavior remain proven
by the `mcp_acceptance` termination tests listed above.

CODING-2943 covers a freshly created Story launched immediately after it is
opened: `@case-mcp-default-agent-launch` repeats that public GraphQL/browser/MCP
flow for three Stories and rejects an explicit error or missing run identity.
`@case-mcp-launch-refusals` checks that refusals carry an error and no success
metadata. Terminal preparation and execution failures log the decision ID,
stable error code and specific terminal-owner reason before projecting the code
to MCP. A pending decision fetched by reconciliation before MCP delivers it
must preserve its own destination session when replayed, rather than ending it
as a previous agent. The public Rust delivery regression creates a Story,
resolves and records its real policy, reads the pending decision, delivers it,
then replays the stale decision through a separately composed launch service:
`studio/src-tauri/crates/execution/ticketry-agent-execution/tests/it/launch_delivery_replay.rs`
(`cargo test --manifest-path studio/src-tauri/Cargo.toml -p ticketry-agent-execution --test it`).
The companion rejected-preparation test in `tests/it/launch_delivery.rs` verifies
the logged reason and stable refusal code while preserving the previous agent.
Its runtime port is disposable; real provider startup remains browser-fixture
evidence, not a paid-provider or native-rendering claim.

## Relevant code

- `studio/src-tauri/crates/surfaces/ticketry-mcp/src`: typed tool composition, capability handlers, scope, handshake, socket lifecycle and termination.
- `studio/src-tauri/crates/app/ticketry-hook/src`: provider stdio bridge and CLI authority modes.
- `studio/src-tauri/crates/foundation/ticketry-data-directory/src`: data-directory ownership guard.
- `studio/src-tauri/crates/foundation/ticketry-provider/src/global_mcp.rs` and `studio/src-tauri/crates/foundation/ticketry-provider/src/codex_global_mcp.rs`: provider registration.
- `studio/src-tauri/crates/app/ticketry-desktop/src/desktop/mcp_runtime.rs`, `studio/src-tauri/crates/app/ticketry-desktop/src/desktop/global_mcp_registration.rs` and `studio/src-tauri/crates/app/ticketry-desktop/src/desktop/rust_runtime_launch.rs`: owned desktop listener, registration gates and launch wiring.
- `studio/src-tauri/crates/config/ticketry-settings/src/global_mcp_setup.rs` and `studio/src-tauri/crates/app/ticketry-desktop/src/desktop/commands/global_mcp_setup.rs`: the persisted setup decision and the main-window command that applies an acceptance in the running app.
- `studio/src-tauri/crates/app/ticketry-desktop/src/desktop/global_mcp_installation.rs`: explicit awaited installation and per-provider outcome projection using the shared registrars without the startup guard.
- `studio/src-tauri/crates/app/ticketry-desktop/src/desktop/global_mcp_connections.rs` and `studio/src-tauri/crates/foundation/ticketry-provider/src/global_mcp_validation.rs`: per-provider check orchestration and configured stdio transport validation.
- `studio/src-tauri/crates/execution/ticketry-launch/src/planning/mcp_profile.rs`: run-specific provider configuration.
- `studio/src-tauri/crates/app/ticketry-dev-tools/src/bin/ticketry_graphql_adapter/mcp.rs`: browser-development MCP listener with the adapter's terminal launcher.
- `studio/src-tauri/crates/execution/ticketry-agent-execution/src/execution/launch_delivery.rs`, `launch_delivery_failure.rs` and `replacement.rs`: shared policy delivery, detailed terminal refusal diagnostics and destination-preserving replacement.

## Gotchas

- Development builds, the GraphQL adapter and launches with data-directory
  overrides skip global registration, even after an accepted setup. Without an
  accepted setup, startup reports `setup_not_accepted`; it does not remove an
  entry written before CODING-2892, but no longer repairs it. Global authority means this local
  instance's projects, not remote access or run-control permission.
- Settings' explicit installer bypasses the once-per-process startup guard,
  while preserving the acceptance gate, development exclusions and run-scoped
  precedence. Accepted intent survives provider failure; a foreign entry is
  never replaced automatically, including on retry.
- Follow [CLAUDE.md](../../CLAUDE.md) and the
  [Work Management route/operation registry](../../studio/src-tauri/crates/worktracking/ticketry-work-management/src/work_management/graphql/operation_registry.rs):
  database-backed public writes bind concrete identity and allowlist writable
  fields; WorkItem parent, blockers, classification, archive and state enter
  the restricted model update. A GraphQL state transition is an exclusive
  patch, never mixed with unrelated fields. MCP convenience tools do not
  authorize replacement per-field GraphQL RPCs or direct database writes.
- A state move, run lifecycle and process termination are separate facts.
  `termination_requested` is a request result; verify terminal/run liveness
  separately. Handoff continuation is deliberately not a stop.
- Browser GraphQL or mocked frontend evidence does not prove socket/bridge
  connectivity, native rendering or actual provider discovery. Keep fixture,
  installed-release and paid-provider claims distinct.

### Tool surface

[`tool_surface.rs`](../../studio/src-tauri/crates/surfaces/ticketry-mcp/src/tool_surface.rs)
composes the compiled edition's published list: 33 tools in Pocock and 38 in Core. There is one registration
mechanism: each capability module returns its own `TypedTools` (one rmcp
`ToolRouter` plus Ticketry's per-tool markers), built only from
[`TypedTool`](../../studio/src-tauri/crates/surfaces/ticketry-mcp/src/tool_surface/typed_tool.rs)
definitions, and `ToolSurface::build` merges them:

| Capability module | Tools |
| --- | --- |
| [`connectivity_tools.rs`](../../studio/src-tauri/crates/surfaces/ticketry-mcp/src/connectivity_tools.rs) | `mcp_ping` |
| [`read_tools.rs`](../../studio/src-tauri/crates/surfaces/ticketry-mcp/src/read_tools.rs) | `get_task_details`, `list_projects`, `list_modules`, `list_issue_types`, `list_tasks`, `get_task_scope_context`, `get_dependency_graph`, `get_issue_type_workflow_settings` |
| [`work_item_tools.rs`](../../studio/src-tauri/crates/surfaces/ticketry-mcp/src/work_item_tools.rs) | `create_task`, `create_sub_task`, `create_review_finding`, `add_task_tags`, `update_task`, `append_task_description`, `update_task_status` |
| [`workflow_policy_tools.rs`](../../studio/src-tauri/crates/surfaces/ticketry-mcp/src/workflow_policy_tools.rs) | `add_/remove_issue_type_workflow_transition`, `set_issue_type_workflow_transition_permission`, `_start_state`, `_auto_start`, `clear_issue_type_workflow_launch_binding`, `upsert_issue_type_workflow_launch_binding` |
| [`dependency_tools.rs`](../../studio/src-tauri/crates/surfaces/ticketry-mcp/src/dependency_tools.rs) | `set_task_blockers`, `add_task_blocker`, `add_task_dependent`, `reparent_tasks` |
| [`attachment_tools.rs`](../../studio/src-tauri/crates/surfaces/ticketry-mcp/src/attachment_tools.rs) | `attach_file` |
| [`launch_tools.rs`](../../studio/src-tauri/crates/surfaces/ticketry-mcp/src/launch_tools.rs) | `run_now`, `execute_dependency_graph`, `launch_default_coding_agent` |
| [`run_termination.rs`](../../studio/src-tauri/crates/surfaces/ticketry-mcp/src/run_termination.rs) | `terminate_current_run` |
| [`sprint_tools.rs`](../../studio/src-tauri/crates/surfaces/ticketry-mcp/src/sprint_tools.rs) | `get_sprint_goals`, `suggest_sprint_story` |
| [`codex_thread_rename.rs`](../../studio/src-tauri/crates/surfaces/ticketry-mcp/src/codex_thread_rename.rs) | `rename_codex_thread` |

`ToolCall` carries the database, the authorized `RunPrincipal`, attachment
storage, launch policy resolver, graph run service, terminal services and
resident Codex title service those handlers use.

CODING-2746 removed the last handwritten pieces: the `registry.rs` schema
construction and name-match routing (deleted in CODING-2745), the
`DispatchOutput` answer type and `dispatch.rs`, the `serde_json::Value`
argument helpers, and the handwritten empty schema for argument-less tools,
which now derives from a typed `NoParameters`. The shared `CommandError`
rendering lives in
[`tool_surface/command_rejection.rs`](../../studio/src-tauri/crates/surfaces/ticketry-mcp/src/tool_surface/command_rejection.rs).
Two guards keep it that way: composition refuses any router route that was not
declared through `TypedTool`, and a source guard fails if a handwritten
object schema, a raw `ToolRoute`/`JsonObject` outside `tool_surface/`, or
`DispatchOutput` reappears.

Everything that needs the tool list reads it from the surface:

- `tools/list`. Bearer connections see only the tools their grant allows.
- `allowed_provider_operations()`: every published name plus
  `provider_lifecycle`. Launched runs are granted this list.
- The provider-mutation exception check
  ([`operation_registry.rs`](../../studio/src-tauri/crates/surfaces/ticketry-mcp/src/operation_registry.rs)),
  which startup runs.

If a name is published twice (by one or two typed routers), or a route reaches
the router without a typed definition, startup fails before the socket binds.
Tools are listed with
`mcp_ping` and `terminate_current_run` first, then the rest alphabetically.

### Call layering

[`service.rs`](../../studio/src-tauri/crates/surfaces/ticketry-mcp/src/service.rs)
`call_tool` runs these steps in order for every tool:

1. **Unknown name.** The call fails with JSON-RPC `invalid_params`.
2. **Authorization.** Each connection opens with an authentication envelope
   ([`connection_handshake.rs`](../../studio/src-tauri/crates/surfaces/ticketry-mcp/src/connection_handshake.rs)).
   On a bearer (run) connection, every call is re-authorized through
   `RunAuthority::authorize` against the grant and the per-run policy. A refusal
   comes back as a structured result such as
   `reason: "authorization_tool_disallowed"`. A global connection (no bearer)
   runs as `RunPrincipal::global()`. The exception is a **run-only** tool
   (`TypedTool::run_only()`: `terminate_current_run`, `get_sprint_goals` and
   `suggest_sprint_story` and `complete_pipeline_step`): it goes through authorization anyway and is refused
   with `{ok:false, error:"caller_run_unbound", reason:"authorization_missing"}`
   before any argument is read. `RunAuthority` still lets an ended run call
   `terminate_current_run`.
3. **Readiness-exempt tools** (`TypedTool::readiness_exempt()`, which today is
   only `mcp_ping`) answer at this point.
4. **Readiness gate.** While `slice2-readiness.json` is present and incomplete,
   the call returns `{ok:false, code:"service_unavailable", phase:"runtime-reconciliation", …}`.
5. **Parsing and handling.** The tool parses its arguments, then runs its
   handler.

Domain scope checks stay inside handlers. These are
[`scope.rs`](../../studio/src-tauri/crates/surfaces/ticketry-mcp/src/scope.rs)
`project`, `task`, `module_id` and `issue_type`, which return `foreign_scope`
and `not_found`. Writes go through the existing work-management commands.
Routing adds no business rules. The workflow-policy tools register through one
`policy_tool` constructor whose parameter types implement `IssueTypeScoped`, so
each of them checks `scope::issue_type` before its write and answers with the
type's refreshed workflow settings; no check depends on the tool name.

### Adding a tool: typed parameters, a handler and a description

```rust
#[derive(Deserialize, JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
struct TaskReference {
    id_or_key: String,
}

TypedTools::default().with(TypedTool::new(
    "get_task_details",
    "Get detailed information about a specific task using its ID or Key (e.g. PROJ-123).",
    |call, TaskReference { id_or_key }| async move {
        let task = scope::task(&call.database, &call.principal, &id_or_key).await?;
        Ok(projection::task_details(&call.database, &task).await)
    },
)
.answers_under_result())
```

That is the whole change. `ToolSurface::build` already merges the module's
`TypedTools`, so `tools/list`, `allowed_provider_operations()` (and with it
every launched run's grant) and the provider-mutation check all see the new
tool without further edits. A new capability module adds one `merge` line in
`ToolSurface::build`. Only a tool that writes outside every Ticketry table —
a provider-owned mutation that generated CRUD cannot serve — also needs a
`PROVIDER_MUTATIONS` record with its evidence in
[`operation_registry.rs`](../../studio/src-tauri/crates/surfaces/ticketry-mcp/src/operation_registry.rs);
startup refuses a record whose tool is missing.

- **Schema.** The published input schema is derived from the parameter type
  (rmcp `schema_for_input`, with `$schema` removed). Use
  `TypedTool::without_parameters` for a tool that takes no arguments; it
  publishes `{"type":"object","properties":{}}` from `NoParameters`. Never
  write a schema by hand.
- **Malformed arguments.** These never become JSON-RPC errors.
  [`argument_rejection.rs`](../../studio/src-tauri/crates/surfaces/ticketry-mcp/src/tool_surface/argument_rejection.rs)
  turns a parse failure into
  `{ok:false, code:"validation", detail, field:"<top-level field>"}`, the
  vocabulary CODING-2726 and CODING-2740 approved for formerly coerced input.
  A `CommandError` from a handler keeps its own code, so a domain refusal of
  well-formed arguments (an unknown `issue_type`, a `null` launch-binding
  `prompt`) is still `field_validation`.
  rmcp's stock `Parameters` extractor would return `invalid_params`, so the
  typed path doesn't use it. Unknown keys follow the parameter type's serde
  policy. The default is to ignore them; `#[serde(deny_unknown_fields)]` is
  for the closed tools.
- **Patch fields** declare
  [`PatchInput<T>`](../../studio/src-tauri/crates/surfaces/ticketry-mcp/src/tool_surface/patch_input.rs)
  with `#[serde(default)]`. A missing key is `Omitted`, `null` is `Null`, and
  anything else is `Value(T)`. Each maps onto work-management `PatchValue`. The
  field publishes the recorded nullable form,
  `{"anyOf":[<T>,{"type":"null"}],"default":null}`.
- **Output.** The handler returns `Result<serde_json::Value, CommandError>`.
  The value is the whole structured result unless the definition declares
  `.answers_under_result()`, which publishes it as `{"result": …}`; keep the
  tool's existing shape. A `CommandError` becomes the shared
  `{ok:false, detail, code, field?, from?, to?}` rejection.
- **Markers.** `.run_only()` and `.readiness_exempt()` add the policies
  described under [Call layering](#call-layering).
- **Provider results.** A provider tool that answers in its own vocabulary
  registers with `TypedTool::with_own_results`: its handler returns the whole
  structured result, and its own function renders malformed arguments from the
  parse failure's `ArgumentError`. `rename_codex_thread` uses it to keep
  `{ok:false, error:"invalid_input", detail}`.

#### Inputs the work-item tools tightened (CODING-2742)

Well-formed calls write the same rows as before. These inputs, which used to be
coerced, are now `validation` rejections that name the field:

- `create_review_finding`: a missing, non-integer or non-positive `line_start`
  or `line_end` (previously treated as 0). The command's own evidence checks,
  such as `malformed_range` for `line_end < line_start`, still apply.
- `create_task`/`create_sub_task`: a wrong-typed `module_id` or `state_name`
  (previously ignored), or a `null` or non-string `description`. An omitted
  `description` is the published default `""`, which the command stores for
  none anyway. `create_sub_task` still publishes no `module_id`, and it ignores
  one if it is sent.
- `update_task`: a wrong-typed `name` or `description` (previously ignored).
  `null` still means omitted and never clears a field.
- Missing or wrong-typed required strings on every tool now name the field
  instead of `arguments`. `add_task_tags` keeps its `tags must be an array.`
  and `tags values must be strings.` messages.

#### Inputs the workflow-policy tools tightened (CODING-2743)

Well-formed calls write the same rows as before, through the same
revision-guarded `workflow`/`catalog` commands. Now `validation`
rejections that name the field:

- A missing or wrong-typed `type_id`, state id or `workflow_revision`
  (previously `field: "arguments"`). `workflow_revision` publishes
  `{"type":"integer","format":"int32"}` and an out-of-range value names it.
- A `null` or wrong-typed `agent_allowed`, `handoff` or `auto_start` is still
  refused, and now always names its field. `agent_allowed` defaults to `true` and
  `handoff` to `false` on `add_issue_type_workflow_transition`, published from
  the typed definition. On `set_issue_type_workflow_transition_permission` both
  stay optional plain booleans: omitted means unchanged.
- `upsert_issue_type_workflow_launch_binding`: a wrong-typed `agent`
  (previously ignored). `prompt`, `profile`, `model`, `reasoning`,
  `required_skills` and `stage_skills` are `PatchInput` fields. `agent` is
  still optional and `null` still means none; `entry_skill` is not published
  and is ignored.
- `set_issue_type_workflow_start_state` publishes `state_id` as required.

#### Inputs the dependency, attachment and launch tools tightened (CODING-2744)

Well-formed calls behave as before, through the same blocker, hierarchy,
attachment, launch policy, graph run and terminal launch services. Now
`validation` rejections that name the field:

- A non-string entry, or a non-array, in `set_task_blockers.blocked_by_ids` or
  `reparent_tasks.task_ids` (previously coerced to `""` and answered
  `not_found`).
- A non-boolean `execute_dependency_graph.reset` (previously `false`).
  Omitted `reset` is still `false`; `agent` is still trimmed, and blank or
  `null` still means no provider override.
- Missing or wrong-typed required strings name the field instead of
  `arguments`.

`reparent_tasks` still publishes and accepts `module_id` (a string or `null`)
and still ignores it: items always take the parent's module. A wrong-typed
`module_id` is now refused. `add_task_dependent` still makes
`dependent_task_id` blocked by `task_id` and answers for the dependent.

#### Run-only and provider tools (CODING-2745)

Well-formed calls behave as before. Termination keeps `continued_by_handoff`
and its run-control codes. The sprint tools keep their sprint UUID, project,
open-sprint, issue_id-xor-proposal and per-run suggestion checks.

- **Reviewed refusal change.** A global connection used to reach the sprint
  handlers and fail on its empty project: `not_found`, `foreign_scope` or a
  field rejection, depending on the arguments. The sprint tools are now marked
  run-only, so every global call gets the `authorization_missing` refusal that
  `terminate_current_run` returns.
- **Closed tools.** `get_sprint_goals`, `suggest_sprint_story` and
  `rename_codex_thread` now refuse unknown keys, matching their published
  `additionalProperties:false`. On the sprint tools this is a
  `validation` rejection naming the key. On `rename_codex_thread` it is
  `invalid_input` with `"<key> is not a rename_codex_thread argument."`
- `rename_codex_thread` keeps `"<field> must be a non-blank string."` for a
  missing, `null`, wrong-typed or blank argument, keeps its trimming rules and
  has no database scope.
- Missing or wrong-typed `goal_id`/`reason` on `suggest_sprint_story` name the
  field instead of `arguments`. Its nullable `issue_id`, `proposed_name` and
  `proposed_epic_id` publish `{"type":["string","null"],"default":null}`.

When you add a tool, register a typed handler in its capability module and
review the golden snapshot diff. CODING-2746 changed no published schema: the
snapshot diff across CODING-2741..2746 is exactly the reviewed changes listed
above.

### Test coverage

| Seam | Test |
| --- | --- |
| Published schemas, names, order and descriptions (the single schema contract) | `tool_surface::tests::published_tools_match_the_golden_snapshot` against [Core snapshot](../../studio/src-tauri/crates/surfaces/ticketry-mcp/src/tool_surface/published_tools.core.golden.json) and [Pocock snapshot](../../studio/src-tauri/crates/surfaces/ticketry-mcp/src/tool_surface/published_tools.pocock.golden.json). The snapshot is canonical (sorted keys); regenerate with `TICKETRY_UPDATE_MCP_GOLDEN=1` and review the diff as public API. |
| Grant inventory | `tool_surface::tests::provider_operations_are_every_published_tool_plus_lifecycle` |
| Duplicate names | `tool_surface::tests::a_name_published_twice_fails_composition` |
| One registration mechanism | `tool_surface::tests::a_route_without_a_typed_definition_never_reaches_the_surface` and `tool_surface::tests::tools_register_only_through_typed_definitions` |
| Answer shape follows each definition (`{"result": …}` or direct, refusals never wrapped) | `each_tool_answers_in_its_declared_shape` in [`tests/mcp_acceptance/work_item_contracts.rs`](../../studio/src-tauri/tests/mcp_acceptance/work_item_contracts.rs) |
| Three-state patch input | `tool_surface::patch_input::tests` |
| Socket behavior: malformed arguments, unknown keys, global and run connections, disallowed tools, `tools/list` filtering, readiness | [`src/tests/typed_tool_surface.rs`](../../studio/src-tauri/crates/surfaces/ticketry-mcp/src/tests/typed_tool_surface.rs) and the listener suites in `src/tests.rs`, `src/tests/connection_sessions.rs` and `src/tests/socket_lifecycle.rs` |
| Work-item create/update tools: malformed and null arguments | [`src/tests/typed_work_item_tools.rs`](../../studio/src-tauri/crates/surfaces/ticketry-mcp/src/tests/typed_work_item_tools.rs) |
| Work-item create/update tools: default and null arguments write the spelled-out rows, and status-gate refusals keep their shape (full command database) | [`tests/mcp_acceptance/work_item_contracts.rs`](../../studio/src-tauri/tests/mcp_acceptance/work_item_contracts.rs) |
| Workflow-policy tools: issue-type scope on all seven, malformed arguments | [`src/tests/typed_workflow_policy_tools.rs`](../../studio/src-tauri/crates/surfaces/ticketry-mcp/src/tests/typed_workflow_policy_tools.rs) |
| Workflow-policy tools: transition defaults, optional permissions, omitted/null/value for each launch-binding patch field, Codex-only profiles (full command database) | [`tests/mcp_acceptance/workflow_policy_contracts.rs`](../../studio/src-tauri/tests/mcp_acceptance/workflow_policy_contracts.rs) and `mcp_stage_skills_use_the_workflow_list_contract` |
| Dependency, attachment and launch tools: scope on the target and every referenced id, per-item reparent project check, malformed ids and `reset`, output shapes with no launch services, `module_id` accepted and ignored | [`src/tests/typed_dependency_launch_tools.rs`](../../studio/src-tauri/crates/surfaces/ticketry-mcp/src/tests/typed_dependency_launch_tools.rs) and `launch_tools::graph_run_contract_tests` |
| Blockers, reversed `add_task_dependent` edge, reparent and launches (full command database) | `mcp_mutations_cover_crud_hierarchy_workflow_and_blockers_through_rust_commands` in `tests/mcp_acceptance.rs`, and `mcp_kill_failure.rs` |
| `set_task_blockers` and `add_task_blocker` each append one `work_item.changed` (`updated`) outbox fact, so the UI and other Macs hear about the edge | [`src/tests/blocker_writes_publish_facts.rs`](../../studio/src-tauri/crates/surfaces/ticketry-mcp/src/tests/blocker_writes_publish_facts.rs) (`cargo test -p ticketry-mcp --lib blocker_writes_publish_facts`) |
| Packaged stdio bridge against a disposable listener | [`ticketry-hook/tests/it/mcp_typed_tools.rs`](../../studio/src-tauri/crates/app/ticketry-hook/tests/it/mcp_typed_tools.rs) and `mcp_runtime.rs` |
| Run-only refusal on global connections, closed-tool unknown keys, `rename_codex_thread` refusal shape and trimming | [`src/tests/typed_run_only_provider_tools.rs`](../../studio/src-tauri/crates/surfaces/ticketry-mcp/src/tests/typed_run_only_provider_tools.rs) |
| Sprint suggestions, termination and handoff, Codex rename against the resident app-server (full command database) | `tests/mcp_acceptance/{sprint_suggestions,termination,codex_rename}.rs` |
| Provider-mutation exceptions | `operation_registry::tests` |
| Adapters own no SeaORM queries and no backend HTTP path | [`src/tests/adapter_boundaries.rs`](../../studio/src-tauri/crates/surfaces/ticketry-mcp/src/tests/adapter_boundaries.rs) |
| Root acceptance, API boundary and crate tiers | `studio/src-tauri/tests/mcp_acceptance.rs` (+ `mcp_acceptance/`), `mcp_kill_failure.rs`, `public_api_boundary_contract.rs`, `crate_tier_layout.rs` |
| Launch-side MCP configuration | `ticketry-launch` tests (`it::workflow_profile_launch`, `gemini_directory_trust`) |

Run them with:

```bash
cargo test --manifest-path studio/src-tauri/Cargo.toml -p ticketry-mcp -p ticketry-hook -p ticketry-launch
cargo test --manifest-path studio/src-tauri/Cargo.toml --test mcp_acceptance --test public_api_boundary_contract
cargo test --manifest-path studio/src-tauri/Cargo.toml --test it -- mcp_kill_failure:: crate_tier_layout::
```

Related docs: [`docs/sprint-suggestion-mcp.md`](../sprint-suggestion-mcp.md) and
[`docs/plans/CODING-1550-mcp-socket-spec.md`](../plans/CODING-1550-mcp-socket-spec.md).
Core browser cases author their disposable workflow through `studio/e2e/core-workflow-fixture.ts`; Core product initialization remains an empty workflow.

Core adds `complete_pipeline_step` for the authenticated current run only and `retry_stage_pipeline_step` scoped to the pipeline work item’s project. Both use typed definitions in `pipeline_tools.rs`; pipeline binding patches are withheld and refused in Pocock.
