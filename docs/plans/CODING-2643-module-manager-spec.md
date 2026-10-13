# Module Manager — CODING-2643

Status: final implementation specification. User approved the draft testing seams and all three proposed product choices on 2026-10-08. Ready for the Tickets stage; no implementation tickets have been created during Spec.

## Problem Statement

Ticketry exposes two competing module lists. The sidebar lists all active modules, while tabs apply presentation visibility and sprint eligibility. Selecting a sidebar row silently restores closed tabs, and sidebar reorder remains available when tab reorder is restricted. Users cannot reliably distinguish hiding a tab from archiving a module, and a permanent resizable column consumes workspace space for a shallow list.

## Solution

Replace the Modules sidebar with one full-screen Module Manager, entered from the bottom-left footer. Keep the module tab strip and footer visible. The manager explains each module's visibility through Open, Hidden, Not in sprint, and Archived groups, supports explicit presentation and record actions, and exposes stories and operational details without replacing the normal work-item workspace.

Esc returns to the previous workspace and focus. Successful Open selects a module tab and closes the manager. Selecting a row for inspection never changes presentation visibility. Close tab changes presentation only; Archive changes the module record only after confirmation.

## User Stories

1. As a Ticketry user, I want a Modules button in the footer, so that I can manage modules without reserving a sidebar column.
2. As a keyboard user, I want a configurable global shortcut and its effective key badge, so that I can toggle the manager quickly.
3. As a user, I want the footer button to indicate that the manager is open, so that its current state is clear.
4. As a user, I want a module count and attention indicator, so that I can recognize project scope and agents needing attention.
5. As a user, I want the tab strip and footer to remain visible, so that project navigation remains recognizable.
6. As a user, I want the project name in the manager header, so that I know which project's modules I am changing.
7. As a user, I want every module in exactly one explained group, so that missing tabs have an understandable reason.
8. As a sprint user, I want grouping and tabs to share sprint eligibility, so that the two surfaces cannot disagree.
9. As a user, I want archived modules in a collapsed section, so that I can inspect them without cluttering active work.
10. As a user, I want search across all module groups, so that hidden or archived modules remain discoverable.
11. As a user, I want collapsible groups and counts, so that I can scan large projects.
12. As a user, I want two-line module rows, identifiers, accent bars, and lifecycle chips, so that modules are distinct from story rows.
13. As a user, I want story, agent, worktree, activity, and folder metadata, so that I can judge a module's current context.
14. As a user, I want expanding a module to show its top-level stories, so that I can inspect its work without opening its tab.
15. As a user, I want a selected-module detail panel, so that folder, sprint membership, and agent information are easy to inspect.
16. As a user, I want selecting a module row to have no restore side effect, so that a closed tab stays closed until I choose otherwise.
17. As a user, I want Open to select an available tab and close the manager, so that navigation takes one deliberate action.
18. As a user, I want Close tab to leave the module and its stories intact, so that I can reduce tab clutter safely.
19. As a user, I want Restore to be explicit, so that presentation changes are understandable.
20. As a user, I want Rename through the existing module update contract, so that the name converges across all surfaces.
21. As a user, I want Archive to require confirmation, so that an accidental click cannot archive work.
22. As a user, I want failures to leave recoverable controls and an error message, so that I can retry without losing context.
23. As a user, I want inline module creation to include folder selection and trust, so that a newly created module is operationally usable.
24. As a user, I want retrying a folder-save failure to reuse the created module, so that retries cannot produce duplicates.
25. As a user, I want drag reorder only for Open modules without a sprint filter, so that ordering matches the tab strip.
26. As a keyboard user, I want arrow navigation, Enter actions, visible focus, and labeled buttons, so that every action is reachable.
27. As a user, I want Esc to restore the previous workspace and focus, so that inspecting modules does not disrupt my work.
28. As a terminal user, I want manager visibility to suppress covered native terminal input and rendering, so that the manager can receive focus safely.
29. As a terminal user, I want closing the manager to preserve sessions and runs, so that inspection does not restart work.
30. As a user with no visible tabs, I want the manager to remain reachable, so that I can recover hidden modules or create a module.
31. As a user on a narrow window, I want module details to remain accessible, so that the manager works without horizontal clipping.
32. As a user switching projects, I want late reads and writes guarded by project identity, so that another project's modules cannot appear or be selected.

## Implementation Decisions

### Ownership and composition

- Implement a focused Module Manager feature, with separate projection, query, view, row, detail, creation, and interaction responsibilities. Keep shell composition thin and files small.
- Apollo InMemoryCache owns server records and client-only application state. UI state includes manager visibility, search, group collapse, row expansion, and selected inspection identity; do not copy module records into a second store. DOM focus references remain transient.
- Mount the manager below the module tab strip and above the footer. Cover the Stories, selected-ticket, Plan, Changes, and terminal work area. Preserve mounted work/session state where lifecycle requires it; propagate inactive visibility and focus to native terminal surfaces.
- Restore the previous surface on close. Restore the invoking focus target when still connected, otherwise the footer Modules button. Successful Open instead focuses the selected module's workspace. Project changes discard stale manager selection and pending navigation.

### Entry and removal

- Footer entry uses Settings-style muted text, hover background, a 14px grid/stacked-squares icon, Modules label, count, attention dot using lifecycle.attention, effective shortcut badge, and active styling.
- Count active non-archived project modules, including hidden and out-of-sprint modules. Attention covers those same modules, using the existing lifecycle attention projection; archived records do not affect the indicator.
- Register a configurable toggle-module-manager action with suggested macOS default Command-Shift-M, validating host reservations and existing conflicts before allocation. Render the registry's effective binding, not a hard-coded glyph string.
- Remove the tab-strip ModulesPaneToggle. Repoint the legacy toggle-sidebar action to the manager for shortcut compatibility; retain its configured binding rather than keeping a sidebar panel. The footer is the visible entry point.
- Remove sidebar components, panel sizing, module cursor routing, and obsolete recovery/onboarding references. Translate persisted layout into the remaining work-area proportions without discarding the user's Stories/workspace split. Empty-workspace recovery opens the manager.

### Projection and reads

- Reuse the effective module-tab projection and module presentation authority; never reconstruct independent sprint eligibility in the manager. Ordinary visibility excludes archived and hidden records. Sprint membership derives from non-archived top-level story membership and supports both a specific sprint and unsprinted work.
- Group precedence is Archived, then Hidden, then Not in sprint, then Open. An archived module is always Archived; an active module with tab_hidden=true is Hidden even when outside the sprint; an active unhidden module excluded by a complete sprint restriction is Not in sprint; all other active unhidden modules are Open. Open is exactly the shared effective projection's module set. Apply hidden flags to the shared sprint projection as well as ordinary tabs, and enable Close tab for Open modules under a sprint filter. Reorder remains disabled while restricted. During incomplete reads, show the existing fallback with an explicit loading state rather than definitive out-of-sprint classification.
- Keep the current canonical project-wide module order within each active group; activity never changes order. Drag reorder is enabled only for Open with no sprint restriction. Partial/read-pending projection must not enable reorder or definitive out-of-sprint actions.
- Add a caller-specific generated GraphQL collection read for archived modules, scoped to the selected project and module level, with complete pagination. The current project-open read excludes archived records; do not broaden normal tab membership accidentally. Merge entities into the existing normalized cache.
- Metadata and detail panels read existing story, lifecycle, worktree, and profile-local folder contracts. Count top-level non-archived Stories for the story metric; count agents/worktrees from their authoritative collections. Do not fabricate activity timestamps or treat an incomplete collection as zero. Show loading, unknown, unavailable, and empty distinctly; load the data needed for complete counts.
- Folder paths remain local-profile links, not planning database fields. Use existing module issue keys, constructed from project slug and sequence number. Do not introduce editable short codes or a schema migration for identifiers.

### Rows, search, and details

- Reuse Stories visual primitives through approved shared boundaries: live search, collapsible group headers, planning row grammar, and ordinary story rows. Do not move domain behavior into generic shared plumbing.
- Approximately 40px module rows have a 3px module accent bar; first line includes chevron, status dot, mono key, name, and lifecycle chips. Second line includes counts, relative activity, and folder path with readable truncation.
- Search module names, identifiers, and local folder paths case-insensitively across every group. Search does not change tab membership. Temporarily reveal matching collapsed groups while searching, restoring their prior collapse state when cleared. Show filtered counts alongside total group counts.
- Expanding a module lazily loads its top-level Stories with the existing canonical story ordering and row component. Expansion is inspection, not module selection or restore. Show per-module loading/error/retry and fetch remaining pages rather than silently truncating.
- Detail panel is about 360px on wide windows. On narrow windows, present detail within the manager as a full-width drill-in with a Back action; retain list/search/cursor state when returning. Include name, identifier, active-profile folder path, derived sprint membership, agents/lifecycle chips, presentation control, and archive danger zone.
- Archived rows are inspection-only in this Story: no Open, Close tab, Restore, Rename, or repeated Archive. Unarchive is outside scope.

### Writes and navigation

- Open never implicitly changes tab_hidden. Hidden modules require an explicit Restore before they can be opened. Explicit Open on an unhidden out-of-sprint module clears the sprint filter, selects the now-visible tab, and closes the manager. Explicit Restore on an out-of-sprint module clears the filter and writes tab_hidden=false only if needed; it leaves the manager open and does not select the module. Restore on a hidden eligible module preserves the filter. For a hidden out-of-sprint module, Restore explicitly clears the filter before unhiding. Ineligible navigation is unavailable until sprint eligibility reads are complete. Ordinary inspection never changes the filter. Label out-of-sprint actions with a visible explanation that they show all modules by clearing the sprint filter.
- Close tab writes tab_hidden=true through the existing module-presentation update. Restore writes tab_hidden=false explicitly. Detail presentation controls use these same contracts. Shared grouping and tabs must converge after success and rollback on failure.
- Rename and Archive use the existing restricted identity-scoped WorkItem update contract. Archive uses a confirmation dialog that names the module and explains the existing cascade semantics before committing. Cancellation performs no write. Preserve server validation, locking, revisions, cascades, and event planning; introduce no per-action RPC.
- After archiving the selected module, choose an eligible remaining module using the existing selection policy, or show empty recovery when none remains. Refetch or update affected active, archived, story, and presentation list membership; stale responses cannot resurrect the archived module.
- Inline creation starts at the top of Open from either header or inline entry. Extract and reuse the existing coherent creation behavior: validate folder, request trust before creation, create through model CRUD, persist the local folder link, reuse identity on link-save retry, preserve scope guards and onboarding, clear the sprint filter as the current create flow does, then select on success. Cancel and trust refusal create nothing.
- Pending writes disable duplicate submits. Failures remain visible with retry and preserve inspection context. Project/filter generation guards prevent stale completion from navigating a different scope.

### Keyboard and focus

- Opening focuses search. Arrow keys navigate visible module/story rows when row-navigation focus is active; text editing retains caret keys. Left/Right collapse/expand rows or groups. Tab reaches individual row actions and header/detail controls. Enter opens an eligible module or activates the focused button; it does not covertly restore.
- Modal and editable-control keymap contexts precede manager navigation. Esc first cancels an active edit or closes an archive/trust dialog; otherwise it closes the manager and restores focus. No terminal listener may consume manager keys while covered.
- Every interactive control has visible focus. Icon-only controls have contextual aria-labels, group headers expose expansion state, selected rows expose selection, and errors announce appropriately. Filter changes retain a valid cursor or choose the nearest remaining visible row.

## Testing Decisions

- Approved primary seam: mount the real Ticketry shell containing footer, tab strip, Module Manager, and workspace under the existing Apollo provider; fake the generated GraphQL transport and local host/trust/terminal adapters. Drive clicks and the production keymap; assert rendered behavior, accessible state, transport writes, and native visibility messages. No new application state store or bespoke component-only test harness is needed.
- Prefer external behavior assertions: visible group membership equals rendered tabs; selection emits no visibility write; Close tab emits presentation update and no archive update; confirmed Archive emits identity-scoped record update; cancellation emits no write.
- Reuse the existing module visibility, picker, reorder, creation, directory trust, sprint navigation, Roadmap-off, and native occlusion acceptance harnesses. Replace sidebar-specific expectations while retaining their behavioral coverage.
- Cover active/hidden/archived/sprint overlaps, unsprinted mode, Roadmap-off, incomplete and paginated reads, no matches, query errors, project switches, late completion, optimistic rollback, retry, archive cascades, selected-module fallback, and reload persistence.
- Cover search across collapsed groups, story expansion, narrow detail navigation, editable-field key precedence, shortcut overrides, Esc focus restoration, no implicit restore, and all controls' accessible names/focus.
- Cover trust refusal before creation, folder validation, duplicate prevention, folder-save retry with the same identity, onboarding anchors, and creation while sprint-filtered.
- Add focused shared-projection tests for the visibility/group truth table. These supplement the shell acceptance seam and should assert contract outputs rather than hook internals.
- Update numbered automated acceptance cases and their matrix together; inspect the current contiguous allocation rather than hard-coding the previously observed count of 591.
- Implementation handoff requires root typecheck, Studio tests, Studio build, and the overhaul acceptance gate. Then launch desktop development with isolated data and verify manager overlay, native terminal occlusion/focus, restoration, creation, and archive against persisted development logs. Spec-stage authoring does not claim those implementation checks have passed.

## Out of Scope

- Implementation ticket creation or application code changes during Spec.
- A new REST API, replacement backend, per-field mutations, mirrored DTOs, generated-file patches, or a second frontend state snapshot.
- A separate module order, activity-based reorder, drag reorder while sprint-filtered, or archive behavior implemented in the browser.
- Module-owned sprint membership, changed tmux/run/session identities, synchronized folder paths, unarchive controls, or a new short-code schema without explicit approval.

## Further Notes

- The private Claude canvas could not be inspected. The Story explicitly allows using its self-contained written requirements. The attached source document restores the folder path in row metadata and the empty footer cell detail lost in rendered text.
- Current ADRs preserve central keymap routing, local-profile folder links, and canonical project-wide manual order. Historical REST/Redux/React Query architecture text is superseded by the current governing Apollo + Rust GraphQL contract.
- **Approved out-of-sprint navigation:** explicit Open/Restore clears the sprint filter; ordinary selection for inspection does not. Open never changes a hidden presentation. Restore remains a separate deliberate action.
- **Approved module identifiers:** use existing project-slug/sequence issue keys; editable BIL/AUTH-style codes are excluded.
- **Approved visibility reconciliation:** hidden flags apply during sprint filtering as well as ordinary visibility. The shared truth table is Archived > Hidden > Not in sprint > Open. Close tab is enabled for Open modules; reorder remains disabled under restriction. This intentionally supersedes the previous sprint projection that ignored hidden flags and disabled Close tab. Update its acceptance expectations with the implementation.
- **Approved testing seams:** user confirmed shell-level acceptance through generated GraphQL and local host adapters, supplemented by shared-projection contract tests. The required to-spec check is complete.
