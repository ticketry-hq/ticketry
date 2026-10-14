# Projects

Studio opens the installation's default project automatically, while retained GraphQL lifecycle contracts support project records without a reachable add-project screen or project switcher.

Surfaces: browser, desktop
Editions: pocock, core

## Sub-features

- `projects-add-record`: Project creation provisions an independent, edition-specific workflow catalogue through the retained GraphQL contract; the current shell exposes no entry to the retained add-project form.
- `projects-default-resolution`: Startup prefers CDN, accepts legacy CODING, and creates Coding only when neither exists.
- `projects-lifecycle`: Identity-bound updates change name/description without changing the key.
- `projects-delete-record`: Deletion attempts transactional aggregate teardown; the migrated case retains the full cascade assertion.
- `projects-selection`: Startup selects the resolved project; internal project changes invalidate previous module and task navigation.

## How to get to it

- Launch Studio using the index's isolated browser or desktop profile. Startup resolves the installation project without a chooser; follow [Startup and service health](startup-and-service-health.md) for the gate and recovery controls.
- No production control or keymap action/default chord opens **Add project**, project rename/delete or a project-switching menu in the current shell. The retained `add-project` modal has **Name**, **Key**, **Create**, **Cancel** and modal confirm/close (Enter/Escape), but no current caller was found that opens it. Do not substitute removed project views or a test helper for a user entry point. Project creation normally occurs during installation/default resolution.
- To verify retained lifecycle behavior, use the existing public GraphQL tests below against disposable data. Their `create_project`, `update_project` and `delete_project` operations are service contracts, not UI controls. Module switching belongs to [Module tabs](module-tabs.md).

## Prerequisites

Normal startup requires the canonical local service. Use a fresh disposable profile to observe missing-default recovery, and fixture projects with unique three-letter keys for lifecycle checks. Never delete or rename the live installation project. Backend lifecycle coverage does not require a linked module folder or a paid provider.

## Expected behavior

- Default resolution selects an existing CDN before a legacy CODING project, irrespective of other project-list positions. With neither, it requests a project named Coding with slug CDN. If creation fails, it refreshes once to adopt a row another attempt may have created; without a matching row it reports failure to bootstrap. A TypeError produces the unavailable outcome; other bootstrap exceptions produce provisioning/retry. Sources: `studio/src/features/studio/lib/defaultProject.ts` and `studio/src/app/startup/bootstrapStudio.ts`.
- Creation uppercases the supplied key, requires exactly three ASCII letters and a valid nonblank name, refuses a duplicate key, and seeds the project's own catalogue in the same transaction. New projects created through this contract have onboarding_required false; installation provisioning has its own first-run rules. Source: `studio/src-tauri/crates/worktracking/ticketry-work-management/src/work_management/commands/catalog.rs`.
- The seeded catalogue depends on the `reviewedWorkflowDefaults` edition capability (CODING-2860). `seed_default_project_catalog` serves both `create_project` and first-run installation provisioning (`studio/src-tauri/crates/execution/ticketry-installation/src/adoption/provisioning.rs`). Pocock seeds the reviewed catalogue: Ideas → Grill → Spec → Tickets → Implement → Review → Done/Cancelled, Story/PathFind/Implementation task types plus Module, transitions, launch bindings and the grill-with-docs / to-spec / to-tickets stage skills. Core seeds only the structural module-level `Module` type with no start state: no states, task-level types, transitions or launch bindings, so a module created there has a null state. `Module` is kept because module creation, onboarding's first-module step and the Module Manager require it (a spec deviation awaiting owner confirmation). Core workflows are to be built afterwards through MCP workflow-builder tools (CODING-2790, not yet built); until then Stories shows **No workflow yet** ([Stories list](stories-list.md)).
- Update binds a project ID and accepts name/description; it does not change the slug. Successful frontend writes update Apollo's project rows. Failed store-level create/update calls return null and show an error toast; there is no reachable current project form whose cancel or retained-input behavior can be exercised.
- Deletion removes the project's blocker edges, issues, workflow transitions, launch bindings, issue types and states before deleting the project inside one transaction (`commands/project_delete.rs`). Frontend cache eviction occurs only after success; failure shows an error and requests no redirect. On selected-project success, the retained store clears bulk selection and returns a surviving project ID or null to its caller.
- Project selection clears module/task selection, reads that project's modules and restores a remembered visible linked module when available. Async completion from an older project visit is ignored. There is no human-facing project chooser or persisted recent-project menu; restarting resolves the installation default again. Module remembrance and tab visibility are separate state.

## Verifying it

The feature suite below now drives browser startup and breadcrumbs plus retained public GraphQL lifecycle contracts. Run outcomes and immutable evidence are recorded in the CODING-2713 handoff; supplementary coverage is distinct by seam:

- Default startup/remembered-module behavior: `studio/src/test/overhaulStartupAcceptance.test.tsx`; run `bun run --cwd studio test src/test/overhaulStartupAcceptance.test.tsx`. It drives bootstrap with mocked service/runtime data; inspect the selected project/module and outcome rather than treating this as installed-app evidence.
- Public GraphQL creation/catalogue isolation and invalid keys: `studio/e2e/features/projects.spec.ts`, cases **provisions its edition's catalogue when a project is created** (`@case-projects-provision-catalogue`) and **refuses a project key that is not exactly three letters** (`@case-projects-invalid-key`); run `bun run --cwd studio test:e2e:feature projects --case projects-provision-catalogue,projects-invalid-key`. Observe uppercase ELC, distinct state IDs and type start states through authoritative reads; rejected keys leave no created project. These are request-level checks, not form automation.
- Edition seeding: Pocock `project_create_returns_the_aggregate_after_seeding_reviewed_defaults` (`studio/src-tauri/tests/work_management_schema/project_aggregate_create.rs`), `fresh_install_projects_persist_and_read_the_reviewed_state_colors` (`studio/src-tauri/tests/reviewed_default_colors.rs`) and the installation crate's `a_fresh_installation_project_has_its_reviewed_catalog`; these return early under core. Core `core_project_create_seeds_only_the_module_type` and `core_fresh_install_and_created_projects_hold_only_the_module_type` read the catalogue back through public GraphQL (`studio/src-tauri/tests/common/project_workflow_catalog.graphql`); the latter also creates a module. Run `cargo test --manifest-path studio/src-tauri/Cargo.toml --features edition-core --test work_management_schema_contract --test reviewed_default_colors`.
- Real-schema deletion: `studio/src-tauri/tests/project_aggregate_delete.rs` installs the recorded Django schema plus the final migration chain with foreign keys enforced, deletes a created project holding a module and a task in a workflow it authors through the public workflow operations (states, task type, start state, transition and launch binding, so the cascade covers populated workflow tables in both editions; CODING-2860 core seeds only the `Module` type) and a migrated project with nested work and blocker edges through public `DeleteWorkTrackerProject`, and proves rollback by refusing the final Project row delete; run `cargo test --manifest-path studio/src-tauri/Cargo.toml --test project_aggregate_delete`. The browser case **deletes a project and cascades its whole aggregate** (`@case-projects-delete-aggregate`) runs unannotated in `studio/e2e/features/projects.spec.ts`.
- Delete under SQLite contention: `studio/src-tauri/crates/surfaces/ticketry-graphql-schema/tests/model_write_contention.rs`, case `project_delete_commits_while_reads_overlap_a_concurrent_writer`, sends `DeleteWorkTrackerProject` while read snapshots overlap another writer's commit and proves the delete waits and commits instead of failing with "database is locked" (CODING-2911). Run `cargo test --manifest-path studio/src-tauri/Cargo.toml -p ticketry-graphql-schema --test model_write_contention`.
- A simplified schema/foreign-key fixture covers ordered deletion and rollback in `studio/src-tauri/tests/work_management_schema/project_aggregate_delete.rs`; run `cargo test --manifest-path studio/src-tauri/Cargo.toml --test work_management_schema_contract ordered_project_delete_rolls_back_and_cleans_references_atomically`. It checks rollback after injected failure and cleanup after removing the trigger on simplified tables; the real-schema test above covers the production migration schema.
- Direct project-selection visit guard: `studio/src/test/overhaulSprintModuleProjectGuardAcceptance.test.tsx` (`overhaul-499`) ignores late startup selection and errors after leaving a project; run `bun run --cwd studio test src/test/overhaulSprintModuleProjectGuardAcceptance.test.tsx`.
- Stale project-visit writes/navigation: `studio/src/test/overhaulModuleManagerWritesAcceptance.test.tsx` (`overhaul-619`) and `studio/src/test/overhaulModuleManagerCreationAcceptance.test.tsx` (`overhaul-627`); run `bun run --cwd studio test src/test/overhaulModuleManagerWritesAcceptance.test.tsx src/test/overhaulModuleManagerCreationAcceptance.test.tsx`. These invoke retained selection seams, not a project-switching UI.
- Add-project UI, project rename/cancel forms and human project switching have no automated production-path coverage because those surfaces are absent. The default resolver's concurrent-create recovery and retained project-update/delete redirect paths are source-grounded; no dedicated automated case for those paths was found. Browser onboarding setup can block request specs before they run; see Gotchas.

## End-to-end suite

Suite: studio/e2e/features/projects.spec.ts

The retained lifecycle contracts have no shell form; their migrated cases use public GraphQL against the browser runner's disposable profile. The rename and default-selection cases explicitly provision the shared task workflow and create their own Story in the real onboarded module through public GraphQL. They do not depend on Pocock's onboarding Story; fresh-project catalogue assertions retain their edition-specific empty/default checks. The cascade case removes the legacy expected-failure annotation so a real defect cannot count as verified.

| Sub-feature | Success | Cancel | Error | Empty | Entry points | Persistence |
| --- | --- | --- | --- | --- | --- | --- |
| projects-add-record | @case-projects-provision-catalogue | n/a: no reachable creation form or cancellable API operation | @case-projects-invalid-key @case-projects-create-recovery | @case-projects-create-recovery | @case-projects-provision-catalogue | @case-projects-provision-catalogue @case-projects-create-recovery |
| projects-default-resolution | @case-projects-default-selection | n/a: startup resolution has no cancellation action | @case-projects-resolution-retry | manual: missing-default installation requires public deletion which fails; legacy CODING cannot be created through the three-letter-key contract; no successful responses are mocked | @case-projects-default-selection @case-projects-resolution-retry | @case-projects-default-selection |
| projects-lifecycle | @case-projects-rename-breadcrumb @case-projects-update-recovery | n/a: no reachable rename form or cancellable API operation | @case-projects-update-recovery | @case-projects-update-recovery | @case-projects-rename-breadcrumb | @case-projects-rename-breadcrumb @case-projects-update-recovery |
| projects-delete-record | @case-projects-delete-aggregate | n/a: no reachable delete confirmation or cancellable API operation | @case-projects-delete-recovery | @case-projects-delete-aggregate | @case-projects-delete-aggregate | @case-projects-delete-aggregate |
| projects-selection | @case-projects-default-selection | n/a: automatic selection has no cancellation action | @case-projects-resolution-retry | n/a: installation bootstrap resolves a default project before the shell opens | @case-projects-default-selection | @case-projects-default-selection |

Internal project-switch visit guards remain supplementary Vitest evidence: there is no production project chooser to drive in the browser.

## Relevant code

- Project and module writes declare their generated operations, exact list refreshes and identity evictions in `studio/src/features/projects/internal`. A committed write is retained if its subsequent read fails; project-create recovery and delete navigation never resend the write.

- `studio/e2e/features/projects.spec.ts`: browser startup, breadcrumbs and retained public lifecycle contract suite.

- `studio/src/features/projects`: retained record lifecycle, selection, project-open reads and Apollo cache ownership; module presentation behavior is expanded in the other entries in this group.
- `studio/src/features/studio/modals/AddProject.tsx` and `studio/src/app/modal/ModalHost.tsx`: retained modal registration, without a reachable current open action.
- `studio/src/features/studio/lib/defaultProject.ts` and `studio/src/app/startup/bootstrapStudio.ts`: default identity resolution and startup selection.
- `studio/src/features/projects/operations/projects.graphql`, `studio/src/features/projects/mutationTransport.ts`, `studio/src/features/projects/queries/index.ts`, and `studio/src/features/projects/store.ts`: public operations, cache adoption and selected-project visit guards.
- `studio/src-tauri/crates/worktracking/ticketry-work-management/src/work_management/project` and `studio/src-tauri/crates/worktracking/ticketry-work-management/src/work_management/commands/catalog.rs`: backend project write contracts and validation.
- `studio/src-tauri/crates/worktracking/ticketry-work-management/src/work_management/commands/default_project_catalog.rs`: edition-chosen catalogue provisioning; `studio/src-tauri/crates/execution/ticketry-installation/src/adoption/provisioning.rs`: its first-run installation caller.
- Reuse the [context map](../../CONTEXT-MAP.md), [Studio language](../../studio/CONTEXT.md), and [Work Management language](../../studio/src-tauri/crates/worktracking/ticketry-work-management/src/work_management/CONTEXT.md) for ownership and vocabulary.

## Gotchas

- The retired project switcher and project views are deliberately absent from `studio/src/features/projects/index.ts`. Mapping an API or internal selection capability does not make it reachable through a current UI control.
- Core projects hold no workflow (CODING-2860). Root Rust suites that create a project and then work items assume the reviewed catalogue and pass only under Pocock. `@case-projects-provision-catalogue` branches on the run's edition: Pocock asserts the reviewed catalogue, core asserts the Module-only slate. It has not yet been run under core.
- CODING-2753 repaired production deletion's catalogue foreign-key refusal (`worktracker_storage_failed`). Attachments, agent runs, automation attempts, graph runs and launched-task records still reference Work Items without a cascade; deleting a project that owns them is refused and rolled back.
- CODING-2708 recorded the stale Modules-pane onboarding setup failure. The current setup uses the Module Manager and passes before this suite; legacy files remain unchanged until CODING-2720.
- The existing [context map](../../CONTEXT-MAP.md) contains old path/ownership descriptions; linked current crate paths above take precedence. No default-project, lifecycle or project-switching behavior is asserted solely from those older references.
