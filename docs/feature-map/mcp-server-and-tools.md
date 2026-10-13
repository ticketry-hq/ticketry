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

The target Ticketry instance must be running, own the selected data directory
and have finished reconciliation. Calls use that directory's `mcp.sock`; there
is no MCP TCP port. Use the index's isolated desktop profile for test writes.
Run mode additionally needs an existing granted run and nonempty launch
authorization. Global mode requires no secret and cannot be combined with a run
ID. Launch tools also require eligible work, module ancestry, configured launch
policy, provider and folder/trust prerequisites; see [Agent launch](agent-launch.md).

## Expected behavior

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
  `human_only_transition`; global authority obeys the same permissions.
- The tool list depends on the compiled edition. The typed composition in
  `ticketry-mcp/src/tool_surface.rs` tags each edition-gated tool with its
  `EditionCapability` (`.requires(...)`). `published_tools()` and
  `allowed_provider_operations()` filter that list through `ticketry-edition`,
  so global connections and run grants list exactly the same tools, in order.
  Pocock publishes 33 tools. Core publishes 36: Pocock's tools plus
  `get_sprint_goals`, `list_sprints` and `suggest_sprint_story`. In Pocock,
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

## Verifying it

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
| `studio/src-tauri/tests/mcp_graph_run_mode.rs`: `execute_dependency_graph` arms a serial Graph Run in Pocock and a parallel one in core | `cargo test --manifest-path studio/src-tauri/Cargo.toml --test mcp_graph_run_mode` and the same with `--features edition-core` | Execution harness with an injected terminal runtime. |
| `studio/src-tauri/crates/app/ticketry-hook/tests/cli.rs`: incompatible modes and no run-to-global fallback | `cargo test --manifest-path studio/src-tauri/Cargo.toml -p ticketry-hook --test cli` | Helper process/CLI seam. |
| `studio/src-tauri/crates/app/ticketry-hook/tests/mcp_global_runtime.rs`: cross-project reads, human-only refusal with state readback, run-termination refusal and offline recovery | `cargo test --manifest-path studio/src-tauri/Cargo.toml -p ticketry-hook --test mcp_global_runtime` | Real bridge/listener plus temporary database; no provider configuration discovery. |
| `studio/src-tauri/tests/mcp_acceptance.rs`: CRUD, hierarchy, workflow, blockers and ordered stage skills | `cargo test --manifest-path studio/src-tauri/Cargo.toml --test mcp_acceptance mcp_mutations_cover_crud_hierarchy_workflow_and_blockers_through_rust_commands` and `cargo test --manifest-path studio/src-tauri/Cargo.toml --test mcp_acceptance mcp_stage_skills_use_the_workflow_list_contract` | Rust command/socket fixture coverage. |
| `studio/src-tauri/tests/mcp_acceptance/sprint_assignment.rs` and `studio/src-tauri/tests/mcp_acceptance/sprint_discovery.rs`: selector assignment, refusal and discovery | `cargo test --manifest-path studio/src-tauri/Cargo.toml --test mcp_acceptance sprint_assignment` and `cargo test --manifest-path studio/src-tauri/Cargo.toml --test mcp_acceptance sprint_discovery` | Temporary database and granted-run fixtures. The sprint suites return early unless the build is core, so run them with `--features edition-core`. |
| `studio/src-tauri/tests/mcp_acceptance/termination.rs`: reply-before-stop, restart, handoff and ticket preservation | `cargo test --manifest-path studio/src-tauri/Cargo.toml --test mcp_acceptance termination` | Injected terminal/process runtime; response is not independent installed-process termination proof. |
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
`studio/src-tauri/crates/foundation/ticketry-provider/tests/claude_global_mcp.rs`
and `studio/src-tauri/crates/foundation/ticketry-provider/tests/codex_global_mcp.rs`;
run them with `cargo test --manifest-path studio/src-tauri/Cargo.toml -p ticketry-provider --test claude_global_mcp`
or `cargo test --manifest-path studio/src-tauri/Cargo.toml -p ticketry-provider --test codex_global_mcp`.
The setup gate is proven by
`studio/src-tauri/crates/app/ticketry-desktop/src/desktop/global_mcp_registration_tests.rs`
(CODING-2892 A4–A6: undecided and skipped starts leave both temporary provider
files byte-identical with reason `setup_not_accepted` and keep the start
available for a later acceptance; development exclusions win over acceptance) and
`studio/src-tauri/tests/global_mcp_setup_settings_graphql.rs` (A1–A3: the
persisted decision desktop startup reads). Run
`cargo test --manifest-path studio/src-tauri/Cargo.toml -p ticketry-desktop global_mcp_registration`
and `cargo test --manifest-path studio/src-tauri/Cargo.toml -p ticketry --test global_mcp_setup_settings_graphql`.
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
disposable Codex-compatible provider through **Run item**. Its `startCalls`
control makes run-scoped calls while the provider is still live, then closes the
bridge. No case uses the developer's socket or data directory. The eight
convergence cases migrated from the retired web-app browser spec keep their exact titles and assertions. Case isolation
exposed order dependencies in three of them, so each now sets up its own
preconditions. The missing-attachment case first attaches the real file whose
single row it guards. The append case waits until the human save is readable
through MCP before appending. Its live-convergence assertion exposed
CODING-2912: `append_task_description` committed without publishing a
work-item fact, so an open ticket never refetched. The append now records an
`updated` fact with the revision it wrote, like every other WorkItem edit. The
regression test is `tests/work_management_status_facts.rs`,
**appending_to_a_description_publishes_the_version_it_wrote** (`cargo test
--manifest-path studio/src-tauri/Cargo.toml --test work_management_status_facts`). The human-only case waits for each manual move to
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

Core browser cases author their disposable workflow through `studio/e2e/core-workflow-fixture.ts`; Core product initialization remains an empty workflow.

Core adds `complete_pipeline_step` for the authenticated current run only and `retry_stage_pipeline_step` scoped to the pipeline work item’s project. Both use typed definitions in `pipeline_tools.rs`; pipeline binding patches are withheld and refused in Pocock.
