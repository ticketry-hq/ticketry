# Settings

Settings configures available providers, launch defaults, conversation instructions, shortcuts and global MCP setup, with explicit commits and a modal-local model change ledger.

Surfaces: browser, desktop
Editions: pocock, core

## Sub-features

- `settings-modal-sections`: Open the singleton Settings dialog and switch Models, Conversations, Keyboard shortcuts, App updates, Global MCP and, in builds that offer chat, [Phone](phone-pairing.md).
- `settings-model-configuration`: Activate providers, register Codex profile names and save the global provider/profile/model/reasoning default.
- `settings-model-refresh`: In Settings > Models, **Refresh models** reads the current model list of each saved, activated provider and applies it without a restart.
- `settings-instant-launch-defaults`: Edit or clear the starter prompt used by new conversations through the shared conversation settings panel, and choose where new agents start (**New agents start in**, Terminal or Chat), which new conversations and ticket runs use when nobody chooses.
- `settings-default-host`: Choose **New agents start in** (Terminal or Chat) in Settings > Conversations, for Conversations and ticket runs; each choice saves the host alone, a row saved before the host existed reads Terminal, and failed reads or saves keep the old host with **Retry**.
- `settings-chat-host-install`: On desktop, download (stating its size), cancel, resume, install from a file or reinstall the pinned T3 Code in the **Chat host** panel under **New agents start in**, with progress, failures with a next step, and the host's own line once installed; before macOS 14 neither control appears. See [Agent chat](agent-chat.md).
- `settings-change-ledger`: Observe pending model changes and their successful commit in the Applied changes log.
- `settings-global-mcp-setup`: Enable previously skipped global MCP setup, retain accepted intent and retry from Settings.
- `settings-global-mcp-registration`: Await shared installation and display per-provider outcomes and actionable guidance without overriding foreign configuration or development isolation.
- `settings-global-mcp-connection-check`: Repeat bounded live checks of each provider's configured connection, with separate progress, outcomes and recovery guidance.

## How to get to it

Use the footer button **Open Settings** or global keymap action `settings` (default E outside editable input). The same opener is available during bootstrap and service-health recovery; see [Startup and service health](startup-and-service-health.md). Native terminal chord routing reaches the same singleton dialog; see [Keyboard navigation and shortcuts](keyboard-navigation-and-shortcuts.md).

Inside the **Studio settings** dialog, use the **Settings sections** tablist. **Refresh models** sits under the provider checkboxes in **Models**. **Models** is the normal initial tab; **Conversations**, **Keyboard shortcuts**, **App updates**, **Global MCP** and **Phone** select their panels. **Phone** appears only in builds that offer chat (`chatAvailable()`); its panel is mapped in [Phone pairing](phone-pairing.md). Global MCP offers **Set up global MCP**, or **Retry global MCP setup** and **Check global MCP connections** after acceptance; the tab and actions support keyboard activation. The conversation workspace also consumes the shared **Conversation configuration** panel; its entry is mapped in [Conversations](conversations.md). Close with **Close dialog**, Escape or the backdrop.

Workflow and issue-type configuration is reached from workspace configuration, not a Settings rail tab; see [Workflows and issue types](workflows-and-issue-types.md). Keyboard customization is detailed in [Keyboard navigation and shortcuts](keyboard-navigation-and-shortcuts.md); App updates runtime coverage belongs to the desktop/system campaign.

## Prerequisites

Browser cases needing task/workflow state explicitly provision their disposable catalogue through `ensureWorkflowFixture` in `studio/e2e/workflow-fixture.ts`, using public generated workflow writes. Core product defaults remain Module-only with no workflow states; empty-catalogue cases omit this fixture.

Beyond the [index baseline](README.md), Models requires successful provider catalog and configurable-capability reads. Provider credentials are unnecessary to edit configuration; saved configuration alone does not prove runnable credentials. No selected project is needed for the host-level Models or Conversations settings. Workflow catalog consumers require the project described in the workflow entry.

Use a wide viewport to inspect the Applied changes log: the sidebar ledger is hidden at the modal's narrow-layout breakpoint. To verify native occlusion, present a native terminal before opening Settings.

Global MCP intent requires no project or provider credentials. Actual provider registration requires installed, packaged Ticketry using its product data directory. Browser/desktop development and data-directory overrides record intent but skip registration. Use temporary provider files for registrar tests; never exercise these writes against live user configuration. See [MCP server and tools](mcp-server-and-tools.md).

## Expected behavior

- Models loads independently of workflow catalogs. Only activated providers appear in launch selectors. The panel registers profile names; Codex owns the profile configuration. Switching provider clears dependent choices through the shared picker. Deactivating the current default provider is refused with **Repoint the launch default before deactivating …** until the default is changed. A new deactivation attempt shows that guidance even after an earlier save failed.
- Editing Models creates outstanding changes. **Save changes** and **Discard** are disabled without changes or while saving. Discard restores the last confirmed catalog. Validation prevents an incompatible configuration from saving. An edit made while a Models save is in flight stays pending, including a revert to the value stored before that save and an unsubmitted edit made while another value is queued; the next Save applies it against the refreshed catalog. Successful save adopts the authoritative response, shows **Model configuration saved.**, clears the unsaved count and commits pending ledger entries. Failed save retains the draft and unsaved count with an error. Reload reads the saved default.
- **Refresh models** asks every provider that is on in the saved catalog, not in the draft, and is disabled when there is none or while a save is in flight. While it runs the button reads **Refreshing…**, ignores presses and keeps focus (`aria-disabled`), and **Refreshing models for claude and codex…** names the providers; reopening Settings joins a refresh that is still running. Each provider is asked and saved on its own:
  - **Refreshed models for codex.** The provider's list replaces its saved models, and Settings, the launch selectors and the workflow editor offer it at once.
  - **codex was not refreshed: …** with the reason (not installed, could not list its models, too slow, unreadable list, or not saved). Its saved models are unchanged; pressing **Refresh models** again retries.
  - **No refresh available for claude.** The provider publishes no model list, so its saved models are its catalog (`CatalogRefreshPolicy::PersistedDatabase`). Only Codex has a live list today (`codex debug models`).

  A request that fails outright shows **Models were not refreshed: …**. A refresh writes model and reasoning rows only: activation, Codex profiles, the saved default and unsaved changes stay. When the default's model is gone it stays selected as **… (unsupported)** with the usual validation alert until another is chosen. A model that a workflow launch names is kept and reported (**codex no longer lists … Kept because a workflow uses it.**).
- The Conversations panel loads the saved starter prompt; missing or malformed fields decode to an empty prompt and false auto-close. The prompt accepts up to 8,000 characters. **Save conversation settings** saves or clears it and adopts the response; **Discard** restores the last save. Load/save errors are visible; a failed save retains the draft for retry. Controls wait for loading/saving. Closing an unsaved panel does not save its draft.
- **New agents start in** (radiogroup **New agents start in**, options **Terminal** and **Chat**, helper **Applies to Conversations and ticket runs.**) appears below the prompt in builds that offer chat (`chatAvailable()`); production builds without chat show nothing. Each change saves at once, sending the saved prompt and auto-close from the cache, never the prompt draft; the choice shows immediately, the group takes no input while saving (busy and `aria-disabled`, so the segment a key moved to keeps focus) and a **Saving…** spinner appears after 300 ms. A failed save puts the saved value back and says **The default host was not saved, so it is still <host>.** with **Retry**, which re-sends the attempted host. A failed read shows **The default host could not be loaded.** with **Retry** and no saveable control. When the chat host is not Ready (and not still Checking), a note **Chat host is not running. When a chat cannot start, you can start it in a terminal instead.** describes the group; Chat stays choosable. Prompt saves use `UpdateInstantLaunchSetting`, which never names `default_host`, so the server keeps the stored host; host saves use `UpdateInstantLaunchDefaultHost` (`$defaultHost: String!`). They are two documents because the server reads a declared but unsupplied variable as an explicit null, which it refuses. Rows saved before the field existed read Terminal, in Rust (`InstantLaunchSettings` serde default) and in the decoder. The conversation composer's Default uses this value and never guesses it: while the setting is still being read the composer holds Start (**Reading the default host…**) instead of running a terminal, so a saved Chat is honoured on the first start of a session; a failed read still counts as Terminal (see [Conversations](conversations.md), Host choice). The mutation's `default_host` argument is nullable: omitted keeps the stored host, explicit null or any value other than `terminal`/`t3_thread` is refused with `instant_launch_setting_invalid` on field `default_host`. Sources: `studio/src/features/settings/instant/DefaultHostControl.tsx`, `studio/src/shared/ui/SegmentedControl.tsx`, `studio/src-tauri/crates/config/ticketry-settings/src/instant_launch.rs` and `studio/src-tauri/crates/config/ticketry-settings/src/app_setting/views/update_instant_launch/mod.rs`; component cases in `studio/src/features/settings/instant/InstantSettingsPanel.test.tsx` and Rust cases in `studio/src-tauri/tests/instant_launch_settings_graphql.rs`.
- **Chat server** (desktop, Phase 6 S7; `studio/src/features/agent-chat/server-mode/`) sits above the Chat host panel whenever Chat is offered: a radiogroup **Chat server** with **Built into Ticketry** and **My T3 Code**. Each change saves at once for the next start; while the saved mode differs from this launch's, the section says **Restart Ticketry to …** (there is no relaunch button) and new chats are refused until restart. **My T3 Code** shows three numbered steps and a **Pairing link** field (plain text, autocomplete off, held only in the form's state, cleared after a successful Connect or a spent link); **Connect** is enabled once the field has text and reads **Connecting…** (`aria-disabled`) while the link is checked. Connected shows the T3 Code version, a warning **Ticketry was tested with T3 Code <pin>.** when the version differs, a sign-in expiry warning under 7 days, and **Disconnect**, confirmed in place (**Disconnect** / **Keep**, focus on Keep, Escape keeps); after Disconnect the section says what is left to remove in T3 Code under Authorized clients. Host states in an attached launch: **T3 Code is not running. Open T3 Code; Ticketry reconnects by itself.** with **Check again** (one poll, never a restart); `serverChanged` and `signInExpired` show their sentences with the connect form. Refusals: live chat work shows **End your <n> live chats first.** (or the tidying-up sentence) beside the control, which stays focusable; link refusals keep or clear the field by whether the link was spent and return focus to it; protocol and scope refusals show the desktop's sentence. Reading disables the choice and shows **Checking the chat server…** after 1 s; an environment override disables it and names `TICKETRY_T3_EXECUTABLE` or the development endpoint file; the browser says **Choosing a chat server needs the desktop app.** The Chat host panel shows only when the launch is not attached. Commands: see [Agent chat](agent-chat.md), Chat-server commands. Sources: `studio/src/runtime/desktopChatServer.ts`, `studio/src/features/agent-chat/server-mode/`; tests `ChatServerBlock.test.tsx`, `chatServerView.test.ts`, `desktopChatServer.test.ts`, `studio/src/test/overhaulChatServerAcceptance.test.tsx` (overhaul-939, 941, 943 page half, 945). Not seen on screen tonight (no desktop app was started); the e2e suite is unchanged.
- **Chat host** (desktop, Phase 5; `studio/src/features/agent-chat/ChatHostInstallPanel.tsx`) sits under **New agents start in** whenever Chat is offered. Desktop offers Chat only once the install status is read and this Mac runs macOS 14 or later (`useChatOffered()`); before macOS 14 both the Default host control and the panel are hidden. The panel shows the install state's sentence and its buttons: **Download chat host (150 MB)** and **Install from a file…** when not installed, **Cancel** with a bar while downloading, **Resume download** for a paused partial, **Finish installing** once downloaded, **Download update (150 MB)** for an older install, **Reinstall (150 MB)** when damaged, and, after a failure, the reason in words with **Retry** (and **Install from a file…** when GitHub is unreachable or the release is gone). Installed shows **Chat host installed (T3 Code 0.1.14).** and the host's line (Starting, **Chat host ready**, or its failure with Retry / Restart chat host). With an external T3 (`TICKETRY_T3_EXECUTABLE` or the development file) it says so and shows only the host line. A Chat default while an install is needed reads **Chat needs the chat host. Download it below.** (or **… Finish installing it below.** when the download is complete). When macOS would not run the managed T3 (`spawnFailed`), the host line offers **Reinstall…**, which asks before deleting the installed copy (**Reinstall (150 MB)** / **Keep it**). The browser runtime has no install member, so the browser shows no panel.
- **Applied changes** starts with **No changes yet.** Models edits appear as pending entries with `--:--`; successful save converts matching entries to applied timestamps. The modal shows the three newest entries, retains model drafts when switching rail tabs, and creates a fresh ledger on remount. Conversation saves do not populate this model ledger. It is not a persisted audit history.
- The modal contains Tab focus and restores prior focus when unmounted. Opening or closing it preserves retained native terminal viewers while the WebView owns modal input. The keyboard and update panels use their own commit/status flows, rather than the Models footer controls.
- Global MCP reads the persisted setup decision. **Set up global MCP** explicitly saves `accepted` using the same restricted app-setting write as onboarding, then awaits the shared desktop installer. Progress is immediate and duplicate activation is disabled. A failed read or save exposes retry; a failed save preserves the prior decision and invokes no registrar. Accepted intent survives reopen/reload and enables **Retry global MCP setup**.
- Explicit registration reruns both idempotent provider registrars even after automatic startup registration ran. Claude Code and Codex each show `registered`, `updated`, `unchanged`, `skipped` or `failed`, with reason/diagnostic and next steps. Partial failure retains acceptance and the other provider's outcome. Foreign entries and unrelated settings remain intact. Development results are **Skipped** with installed-app guidance, never fabricated success.
- Accepted setup/installation validates each configured connection after listener readiness. **Check global MCP connections** repeats validation without rewriting provider configuration or changing accepted intent. Each provider shows **Checking connection…**, then **Connected**, **Connection failed** or **Connection check skipped** with recovery guidance. Registration outcomes do not imply connection success. Duplicate setup/check actions are disabled while pending; mixed outcomes remain separate. Browser/development skips explain that installed Ticketry is required. Missing configuration/provider, refused registration, missing executable, offline listener, timeout and invalid response are reported safely; the probe cleans up and does not block app readiness.

## Verifying it

Prefer dialog **Studio settings**, tablist **Settings sections**, region **Model configuration**, checkboxes **Activate claude/codex/gemini**, comboboxes **Agent/provider**, **Model**, **Reasoning**, textbox **New Codex profile**, and buttons **Remove Codex profile {name}**, **Save changes** and **Discard**. `settings-scroll-container` identifies the Models scroller. Observe **Settings commit actions**, the unsaved count and log **Applied changes**; inspect pending/applied `data-tone` values. Conversations uses textbox **Conversation starter prompt** and **Save conversation settings**. Wait for the saved/error message, then reopen/reload and read the authoritative persisted settings before claiming persistence.

| Existing coverage | What it establishes | Narrow command |
| --- | --- | --- |
| `studio/src/test/overhaulProviderCatalogColdStoreAcceptance.test.tsx` | Workflow editor store initialization leaves the provider catalog unread; overhaul-840 cold-opens Settings from the footer after that initialization, reports a failed catalog read, and reopens onto the saved default without an update. | `bun run --cwd studio test src/test/overhaulProviderCatalogColdStoreAcceptance.test.tsx` |
| `studio/src/test/overhaulSettingsAcceptance.test.tsx` | overhaul-22 cold Models opening without workflow catalog reads; overhaul-122 shortcut persistence; overhaul-368 accessible binding names; additional cases cover model validation, discard/save failure, ledger, close/Escape and focus. | `bun run --cwd studio test src/test/overhaulSettingsAcceptance.test.tsx` |
| `studio/src/test/overhaulInstantSettingsAcceptance.test.tsx` | overhaul-203 edits/clears the prompt; overhaul-313 preserves failed drafts, retries, discards and reports failed reads using a substituted GraphQL runtime. | `bun run --cwd studio test src/test/overhaulInstantSettingsAcceptance.test.tsx` |
| `studio/src/test/overhaulCodexProfilesAcceptance.test.tsx` | overhaul-297 registers/deduplicates/selects/saves/removes profiles and disables model/reasoning for a selected profile; CODING-1826 covers ledger additions/removals. | `bun run --cwd studio test src/test/overhaulCodexProfilesAcceptance.test.tsx` |
| `studio/src/test/overhaulModelRefreshAcceptance.test.tsx` | overhaul-951 to 958: refresh success, busy state, no overlap, launch selector and cold readback; dirty draft kept; activation, profiles and a vanished default kept; mixed, failed and refused refreshes with retry; no saved provider; reopening during a refresh. Uses a stateful substituted GraphQL server. | `bun run --cwd studio test src/test/overhaulModelRefreshAcceptance.test.tsx` |
| `studio/src/test/overhaulWebSettingsReachabilityAcceptance.test.tsx` | overhaul-217/218/219 opens Settings during bootstrap connecting, failed health and pending health. | `bun run --cwd studio test src/test/overhaulWebSettingsReachabilityAcceptance.test.tsx` |
| `studio/src/test/overhaulSettingsNativeOcclusionAcceptance.test.tsx` | overhaul-117 footer open/close over a native viewer, plus singleton native-chord entry, with a substituted native runtime. | `bun run --cwd studio test src/test/overhaulSettingsNativeOcclusionAcceptance.test.tsx` |

For Global MCP, use region **Global MCP setup**, buttons **Set up global MCP**, **Retry global MCP setup**, **Check global MCP connections** and **Retry loading global MCP setup**, status **Setting up global MCP…**, and regions **Claude Code registration** / **Codex registration** and **Claude Code connection** / **Codex connection**. Read `global_mcp_setup_setting` through GraphQL and reload before claiming persisted acceptance. Numbered Studio acceptance in `studio/src/test/overhaulGlobalMcpSetupSettingsAcceptance.test.tsx` covers the Settings/runtime boundary, including partial provider failure and retry; temporary-file installer tests in `studio/src-tauri/crates/app/ticketry-desktop/src/desktop/global_mcp_installation_tests.rs` establish explicit retry, writer safety and development exclusions. Configured-stdio probe evidence is mapped in [MCP server and tools](mcp-server-and-tools.md). These do not establish installed CLI discovery.

Browser proof lives in the [End-to-end suite](#end-to-end-suite): `bun run --cwd studio test:e2e:feature settings`. It drives the footer and E entry points, every rail section, close by button/Escape/backdrop with Tab containment and focus restoration, the guarded default-provider deactivation, Codex profile registration, a failed and retried Models save with its ledger entries, the narrow-layout ledger hiding and remount, and the Conversations prompt from both the rail and the **Configure Conversations** section header, including read/save failures, the 8,000-character cap, close-without-save and reload. The Models database case reads `state.db` in the runner-owned profile through `studio/scripts/read-persisted-model-settings.mjs` (`node --test studio/scripts/read-persisted-model-settings.test.mjs`). The cases moved from the retired legacy Models-database and web-app specs are `@case-settings-models-database` and `@case-settings-every-section`.

Model refresh (`settings-model-refresh`): the runner's `codex` wrapper answers `debug models` from a file the case writes (`setLiveCodexModels` / `failLiveCodexModels` in `studio/e2e/settings-support.ts`, `studio/e2e/fixtures/provider-models.mjs`), so the real Rust command, parser and database run. `@case-settings-model-refresh` holds the request to check the busy state, then checks both outcomes, the kept draft and default, the stored rows and a reload. `@case-settings-model-refresh-failure` covers a failing Codex command, a failed request, the retry, and a default whose model is gone. Rust evidence: `cargo test -p ticketry-settings --test provider_model_refresh` (per-provider transactions, rollback, retained models), `-p ticketry-provider --test model_catalog` (list parsing) and `-p ticketry-tool-discovery` (bounded command output).

Default host (`settings-default-host`, shared bodies in `studio/e2e/chat-host-support.ts`): `@case-settings-default-host-save` saves Chat through the API, strips `default_host` from the `LoadInstantLaunchSetting` answer to show that an older row reads **Terminal**, then reloads to Chat, clicks **Terminal** and checks that only the host changed and survives reload. `@case-settings-default-host-error` fails the read (**The default host could not be loaded.**, **Retry**, no radiogroup), then fails an ArrowRight save (**The default host was not saved, so it is still Terminal.**, stored host unchanged) and saves Chat on **Retry**. The browser shows the chat-host note because it always reports the host Off.

Not proven in the browser: native-chord entry and native terminal occlusion (desktop only), real restart persistence of the installed app, and refusing a Models save for an incompatible value, which the pickers cannot reach by themselves because Model and Reasoning only offer catalog values for the chosen provider (a refresh that withdraws the default's model does show the alert, `@case-settings-model-refresh-failure`). Vitest substitutes above remain the evidence for those paths.

## End-to-end suite

Suite: studio/e2e/features/settings.spec.ts

Each case runs in its own disposable profile (`isolation: "case"`) because Models, Conversations and global MCP intent write host-wide settings. Failure cases abort the named GraphQL operation at the network boundary; every saved configuration reads Rust state back. The catalog-read case holds the real project-open request, which also contains the provider catalog, and opens Settings from the connecting gate before aborting its catalog read; it then releases the real request and reopens Settings after restoring the network. The startup-entry case opens and cancels Settings from both connecting and unavailable gates before restoring the real workspace. Global MCP cases seed the onboarding `skipped` decision using its restricted public GraphQL write, then drive Settings to save accepted intent, retry read/save failures and reload; [Onboarding](onboarding.md) proves the actual first-run skip. Browser registration outcomes remain the real development exclusions. Desktop provider-file failures/retries are covered separately through the runtime and temporary-file seams above.

| Sub-feature | Success | Cancel | Error | Empty | Entry points | Persistence |
| --- | --- | --- | --- | --- | --- | --- |
| `settings-modal-sections` | @case-settings-sections-entry-and-close @case-settings-every-section @case-settings-startup-entry | @case-settings-sections-entry-and-close @case-settings-startup-entry | @case-settings-startup-entry | n/a: The rail always lists the same sections (Phone only in builds that offer chat). | @case-settings-sections-entry-and-close @case-settings-startup-entry | n/a: The selected section is transient UI state with nothing to store; Settings reopens on Models. |
| `settings-model-configuration` | @case-settings-models-database @case-settings-models-inflight-edit @case-settings-every-section @case-settings-codex-profiles | @case-settings-every-section @case-settings-default-provider-guard | @case-settings-default-provider-guard @case-settings-change-ledger @case-settings-models-load-recovery | @case-settings-codex-profiles | @case-settings-models-database @case-settings-sections-entry-and-close | @case-settings-models-database @case-settings-codex-profiles @case-settings-change-ledger |
| `settings-model-refresh` | @case-settings-model-refresh | n/a: A refresh has no cancel; each provider either applies whole or keeps its saved models. | @case-settings-model-refresh-failure | n/a: With no saved provider the button is disabled and says why (overhaul-957). | @case-settings-model-refresh | @case-settings-model-refresh |
| `settings-instant-launch-defaults` | @case-settings-conversation-prompt @case-settings-conversation-header-entry @case-settings-conversation-default-host | @case-settings-conversation-prompt | @case-settings-conversation-failures @case-settings-conversation-default-host | @case-settings-conversation-prompt | @case-settings-conversation-prompt @case-settings-conversation-header-entry @case-settings-conversation-default-host | @case-settings-conversation-prompt @case-settings-conversation-failures @case-settings-conversation-default-host |
| `settings-default-host` | @case-settings-default-host-save | n/a: Each choice saves at once, with no cancel step. | @case-settings-default-host-error | @case-settings-default-host-save | @case-settings-default-host-save @case-settings-default-host-error | @case-settings-default-host-save |
| `settings-chat-host-install` | desktop-only: A download needs the desktop install commands (overhaul 931 and ChatHostInstallPanel.test.tsx). | desktop-only: Cancel and Resume need the desktop install commands (overhaul 932). | desktop-only: Install failures and refusals need the desktop install commands (overhaul 933, ChatHostInstallPanel.test.tsx for refusals and commandFailed, chatHostInstallCopy.test.ts for failure copy). | @case-settings-chat-host-install-absent | @case-settings-chat-host-install-absent | desktop-only: The installed release lives in the desktop data directory (overhaul 935). |
| `settings-change-ledger` | @case-settings-change-ledger | @case-settings-change-ledger | @case-settings-change-ledger | @case-settings-change-ledger @case-settings-conversation-header-entry | @case-settings-change-ledger | @case-settings-change-ledger |
| `settings-global-mcp-setup` | @case-settings-global-mcp-install @case-settings-global-mcp-retry | @case-settings-global-mcp-install | @case-settings-global-mcp-retry | n/a: Setup is a fixed explicit choice, with no provider-dependent empty state. | @case-settings-global-mcp-install @case-settings-sections-entry-and-close | @case-settings-global-mcp-install @case-settings-global-mcp-retry |
| `settings-global-mcp-registration` | desktop-only: Provider registered/updated/unchanged outcomes require packaged product-data registration; browser development always skips. | n/a: An accepted installation attempt has no cancel step. | desktop-only: Partial provider-file failures and same-process retry require the installed-app registration seam; numbered acceptance and Rust temporary-file tests cover it. | @case-settings-global-mcp-install @case-settings-global-mcp-retry | @case-settings-global-mcp-install @case-settings-global-mcp-retry | @case-settings-global-mcp-install @case-settings-global-mcp-retry |
| `settings-global-mcp-connection-check` | desktop-only: Connected requires configured-provider stdio validation; browser development reports exclusions. | n/a: A bounded connection check has no cancel step. | desktop-only: Timeouts, offline bridges, invalid responses and mixed outcomes use the configured desktop probe and numbered runtime acceptance. | @case-settings-global-mcp-connection-check | @case-settings-global-mcp-connection-check | @case-settings-global-mcp-connection-check |

## Relevant code

- `studio/src-tauri/crates/config/ticketry-settings/src/provider_catalog_migrations`: validated provider migration descriptors retain historical identities, transaction/ledger verification and startup order; installation composes the registry with non-catalog schema steps, including sprint rank migration 0065.
- `studio/src/shared/editorLifecycle`: shared scoped drafts and serialized saves preserve edits made during an in-flight write, including a revert to the old value. Models retains explicit Save/Discard; launch configuration remains autosave and keeps required-skill identifiers and stage-skill availability/canonicalization behavior.


- Conversations reads and writes now use the one Apollo client and the shared editor lifecycle at `studio/src/shared/editorLifecycle`. Saving adopts the authoritative response into the cached read; clean drafts follow authoritative changes, dirty drafts retain edits, and switching away still discards an unsaved Conversations draft. Models keeps its existing explicit save and retained-tab behavior.

- `studio/src/features/settings`: host setting operations and generated documents, conversation panels, model/workflow ledger helpers, and Apollo-backed adapters for project type/state/capability consumers; the latter behaviors are mapped in [Workflows and issue types](workflows-and-issue-types.md).
- `studio/src/features/studio`: Settings modal/frame, keyboard modal adapters, project/module and status/parent modals, launch-chain adapters and shared Studio helpers. This is a consumed adapter area, not another product workspace: AddProject/default-project behavior is mapped in [Projects](projects.md); AddModule/folder validation in [Module folders and trust](module-folders-and-trust.md) and [Module Manager](module-manager.md); StatusUpdate/ParentUpdate in [Ticket details](ticket-details.md); PlanFeature's prompt/folder/provider chain in [Agent launch](agent-launch.md) and [Conversations](conversations.md); keyboard panels/live-terminal cycling in [Keyboard navigation and shortcuts](keyboard-navigation-and-shortcuts.md). Its remaining type/path helpers support these consumers.
- `studio/src/features/workflows/ModelConfigurationPanel.tsx` and `studio/src/features/workflows/LaunchDefaultPicker.tsx`: provider/profile drafts, default selection, validation and authoritative commit callbacks.
- `studio/src/features/workflows/ModelRefreshControl.tsx` and `studio/src/features/workflows/providerModelRefresh.ts`: the refresh button and its outcomes, and the declared mutation that updates the cached models.
- `studio/src-tauri/crates/config/ticketry-settings/src/provider_model_refresh.rs`: the refresh itself; `studio/src-tauri/crates/surfaces/ticketry-graphql-schema/src/provider_model_source.rs` runs the provider command. Why it is a named operation: [write audit](../seaography-overrides/provider-model-refresh.md).
- `studio/src/app/shell/StudioFooterActions.tsx`, `studio/src/app/modal/modalStore.ts` and `studio/src/app/modal/ModalHost.tsx`: production opener and singleton modal hosting.
- `studio/src/app/navigation/keymapBindings.ts` and `studio/src/app/navigation/nativeTerminalChords.ts`: default Settings binding and native entry routing.
- `studio/src/app/shell/ticket-workspace/selected-ticket/SelectedTicket.tsx`: workspace consumption of conversation configuration.
- `studio/scripts/read-persisted-model-settings.mjs`: isolated database evidence used by the browser Models test.
- `studio/src/features/global-mcp`: persisted setup decision, installation runtime boundary, per-provider feedback and Settings panel; onboarding consumes the same decision and installer.
- `studio/src/runtime/desktopRuntime.ts` and `studio/src-tauri/crates/app/ticketry-desktop/src/desktop/commands/global_mcp_setup.rs`: awaited main-window installer command; the shared registrars and safety gates are mapped in [MCP server and tools](mcp-server-and-tools.md).
- `studio/src-tauri/crates/app/ticketry-desktop/src/desktop/global_mcp_installation.rs`: explicit awaited installation and outcome projection, independent of the automatic startup guard.

## Gotchas

- Apollo alone owns the provider catalog. The workflow editor store's `providerCapabilities` is a read-only view of that catalog and never writes provider rows back (CODING-2913): its initial empty value once seeded a synthetic empty catalog that cold Settings adopted instead of reading Rust. `@case-settings-models-load-recovery` and overhaul-840 guard that a cold Models open reads the real catalog, reports a failed read and recovers on reopen without saving.
- The visible rail says **Conversations**; `instant` and `instant_launch` remain implementation/storage names. Auto-close remains a stored field and is passed back unchanged by prompt and host edits, but there is no visible auto-close control. Prompt and host saves run one at a time (`instantLaunchSaveQueue.ts`), so neither overwrites the other with a stale value. Do not invent that UI from the stored shape.
- Catalog saves and model default readback use the existing generated GraphQL operations; there is no product REST API. Follow [CLAUDE.md](../../CLAUDE.md) and the [Work Management context](../../studio/src-tauri/crates/worktracking/ticketry-work-management/src/work_management/CONTEXT.md). Link the [route/operation registry](../../studio/src-tauri/crates/worktracking/ticketry-work-management/src/work_management/graphql/operation_registry.rs) rather than cloning its exceptions. When verification also moves a WorkItem, use its identity-scoped update with an exclusive state patch; agent-origin transitions obey workflow permissions, including human-only edges, as detailed in [MCP server and tools](mcp-server-and-tools.md).
- Models stays mounted while its tab is hidden; its draft survives rail navigation. Conversations is conditionally mounted, so switching away loses its unsaved draft. Closing is not a save operation or a confirmation flow.
- The Applied label also contains pending entries. Ledger timestamps and displayed entries are modal-local feedback, not database evidence; inspect the saved catalog or database independently.
- The legacy browser Settings case's historical title overstates its rail coverage; the feature suite's sections case visits every section. Native focus and installed-app restart persistence remain unverified in the browser.
- `studio/src/features/studio` is a code-location pointer under Relevant code, not a sub-feature: its consumed modals are proven by the suites of the entries that own them.
- Model is a catalog select, not free text. Tests choose catalog values with `selectOption`; a stored `global_default` now carries `profile`, which the database oracle script mirrors from the Rust reader.
- A refresh removes models the provider no longer lists, except those a workflow launch names and the shipped `glm-5.3-flash`, which Codex never lists. A model added only by a catalog migration therefore disappears after a refresh if Codex does not list it.
- Global MCP acceptance persists; per-attempt registration feedback is transient. A saved acceptance or development skip is not installed provider configuration, a live connection check or a real CLI launch. Explicit retry must bypass only the startup guard, never the acceptance/product-data safety gates.

### Versioned provider catalog registry

The settings capability owns the supported provider models and reasoning levels.
These migrations ship the starting rows; [Refresh models](#expected-behavior) later
replaces a provider's rows with its live list.
Its private registry is
[`catalog_registry.rs`](../../studio/src-tauri/crates/config/ticketry-settings/src/provider_catalog_migrations/catalog_registry.rs).
One entry records a migration id, ledger table, source commit, numbered chain
position, provider slug, missing-provider policy, and model names with their
ordered reasoning levels. The historical entries are immutable: preserve their
identities, provenance, content and positions. The ledger version remains
`PROVIDER_CATALOG_MIGRATIONS_VERSION = 1`.

#### Add a model or change its reasoning levels

1. Add a **new versioned entry** in `catalog_registry.rs` and include it in
   `REGISTRY` in increasing step order. For a reasoning change, name the existing
   model and supply its complete new reasoning list; never edit its old entry.
   Set `handler: None`, choose the recognised provider slug, and supply unique
   migration and ledger identities with the actual 40-character source commit.
   Model and reasoning names must be nonblank, trimmed and unique within their
   entry/model. An empty reasoning list means no configurable reasoning.
2. Take the **next unused chain step number** across both the catalog registry
   and installation's
   [`non_catalog.rs`](../../studio/src-tauri/crates/execution/ticketry-installation/src/final_schema_migrations/non_catalog.rs).
   Inspect both sources before choosing the number; do not fill historical gaps
   or renumber old steps. Registry validation rejects duplicate ids, ledgers or
   steps and non-increasing catalog order. Installation validates the merged
   chain and rejects catalog/non-catalog step collisions before executing it.
3. Update the expected-catalog tests, including model names/reasoning and the
   expected appended migration descriptor/order where those are asserted.
   The primary full-install expectations are in
   [`final_schema_migration_chain/support.rs`](../../studio/src-tauri/tests/final_schema_migration_chain/support.rs)
   and [`installation_adoption.rs`](../../studio/src-tauri/tests/installation_adoption.rs).

That is one registry entry plus test expectations. A normal model change needs
no new migration wrapper, settings export, public-API fixture entry, installation
runner call, or owned-ledger declaration. `bun run reuse:check` blocks a new per-model
module in `provider_catalog_migrations/` unless its
[exception registry](../../scripts/reuse-gate/provider-catalog-exceptions.mjs)
lists it. The existing
`provision_provider_catalog` remains the baseline provisioning entry point;
versioned changes run through the registry on fresh installs and upgrades.

#### Application and integration seams

[`catalog_runner.rs`](../../studio/src-tauri/crates/config/ticketry-settings/src/provider_catalog_migrations/catalog_runner.rs)
validates before opening the transaction, verifies existing ledger provenance,
defers when required tables are absent without recording a ledger, resolves the
provider, applies the content and writes the ledger atomically. Reconciliation
upserts models/reasoning rows, preserves existing model ids, deletes stale joins
and inserts missing joins. Rerunning an accepted ledger leaves rows unchanged.
Missing-provider `Fail` rejects without a ledger; `Skip` records the historical
no-op. Spark and the Astra rename retain `Skip`.

Ordinary entries need provider, model and reasoning-join tables; they need the
reasoning-level table only when they declare levels. The intentional `0057`
GLM Flash correction requires the join table its reconciliation already touches:
an incomplete schema now defers and retries instead of failing its join delete.

The **rename-handler exception** is `CatalogHandler::RenameAstra`, implemented
in focused private
[`codex_6_astra.rs`](../../studio/src-tauri/crates/config/ticketry-settings/src/provider_catalog_migrations/codex_6_astra.rs).
It renames `gpt-5.6-astra` to `gpt-6-astra` in place, retaining the model id and
historical no-op cases. A handler is only for behavior that model reconciliation
cannot express; an entry cannot declare both a handler and models. Transaction
and ledger ownership remain in the shared runner.

The crate-root contract is `provider_catalog_migrations()`, the read-only
`ProviderCatalogMigration` descriptor (`migration_id`, `ledger_table`, `step`),
and `install_provider_catalog_migration(database, descriptor)`. Content and
implementation modules stay private. The seven per-model installers and fourteen
per-model constants are removed; the generic surface, provisioning and version
remain in [`lib.rs`](../../studio/src-tauri/crates/config/ticketry-settings/src/lib.rs).

Installation's
[`final_schema_migrations.rs`](../../studio/src-tauri/crates/execution/ticketry-installation/src/final_schema_migrations.rs)
merges catalog descriptors with non-catalog steps, retaining historical
`ORDERED_MIGRATION_IDS` and error labels. Its
[`classification/rust_ledger.rs`](../../studio/src-tauri/crates/execution/ticketry-installation/src/classification/rust_ledger.rs)
discovers owned catalog ledgers from the same descriptors at the catalog version
and refuses future ledger versions.

#### Test seams and delivery gates

| Seam | Coverage |
| --- | --- |
| Settings `catalog_registry/tests.rs`, `catalog_validation/tests.rs` | Frozen historical data; entry validation; identity, ledger and step uniqueness/order. |
| Settings `catalog_runner/tests.rs` | A synthetic next model without a new wrapper; rerun identity; reasoning reconciliation; rejected entries without writes; deferred tables; missing-provider policies. |
| Settings `historical_compatibility_tests.rs`, `historical_installs_tests.rs` | Historical catalog/default identities; rename no-op cases; empty reasoning; intended Flash join-table deferral and retry. |
| Settings `tests/provider_catalog_migrations.rs` | Generic public descriptors; every registered step's tampered provenance, trigger rollback/retry and unchanged rerun ledger. |
| Installation `final_schema_migrations/tests.rs` | Frozen historical chain; increasing steps; cross-source collision rejection; historical error labels. |
| Studio Rust `final_schema_migration_chain`, `installation_adoption`, `catalog_registry_installation`, `installation_classification` | Fresh and partial historical-ledger installations, defaults/ids on reopen, registry ledger classification and future-version refusal. |
| Studio Rust `provider_catalog`, `codex_6_1_catalog`, installation `sprint_migration_chain` | Catalog selection/reopen and rollback behavior; surrounding chain integration. |
| Studio Rust `public_api_boundary_contract` | Exact deliberate exports against `tests/fixtures/public-api.txt`. |
| `overhaulProviderCatalogRuntimeAcceptance.test.tsx` | Existing runtime cases overhaul-79, overhaul-391 and overhaul-407: saved GraphQL catalog/defaults converge and persist on reopen. |

Run `npm run test:catalog-append` to append a synthetic catalog entry in an
isolated source snapshot and exercise both sprint/fresh-install acceptance
tests, model/ledger idempotence, and the frozen historical chain-prefix guards.
The live registry and application data stay untouched.

Run focused Rust suites and settings unit/integration tests, then from the root
run `npm run typecheck`, `npm run test --workspace @worktracker/studio`,
`npm run build --workspace @worktracker/studio`, and
`npm run test:overhaul --workspace @worktracker/studio`. This refactor expects no
user-visible change; the provider-catalog runtime acceptance cases must stay green.

### Settings editor lifecycle

[`shared/editorLifecycle/`](../../studio/src/shared/editorLifecycle) owns the
draft, hydration, save and feedback lifecycle of an editor over one
authoritative value (CODING-2729,
[spec](../plans/CODING-2729-settings-editor-lifecycle-spec.md)). It never
fetches: loading, load failure and the authoritative value come from the
caller's Apollo read, and the save binding owns transport and cache effects.
It imports nothing from `app/`, `features/` or `state/`;
[`moduleBoundaries.test.ts`](../../studio/src/app/__tests__/moduleBoundaries.test.ts)
and the architecture lint
([`frontend-architecture-lint.mjs`](../../studio/scripts/frontend-architecture-lint.mjs))
enforce that.

#### Guarantees

The draft follows five rules
([`draftTracking.ts`](../../studio/src/shared/editorLifecycle/draftTracking.ts)):

1. An identity change resets the draft to the new identity's authoritative
   value, not dirty.
2. The first authoritative value for an unhydrated identity is adopted, not
   dirty.
3. A later authoritative change is adopted only while the draft is clean. A
   dirty draft is never overwritten by a refresh.
4. Marking a value saved clears dirty only when the current draft still equals
   that value.
5. Discard restores the current authoritative value and clears dirty.

The draft is component-local unsaved input. It is never written to a store or
the Apollo cache and is lost on unmount.

Save sequencing
([`saveSequencing.ts`](../../studio/src/shared/editorLifecycle/saveSequencing.ts))
has two modes:

- **Explicit commit** (`mode: "commit"`): validate, then send the current draft.
  At most one save per identity runs at a time; a request while one runs is
  ignored. Success marks the sent value saved and, if the draft still equals it,
  shows the binding's authoritative response; the outcome is saved. An edit made
  during the save stays dirty. Failure keeps the draft dirty and editable; the
  outcome is failed with the error.
- **Autosave** (`mode: "autosave"`): a serialized latest-wins queue per
  identity. Only the newest pending input is retained, and each save, including
  its authoritative refresh, completes before the next starts. The first error
  is reported after the queue drains. The queue clears `running` inside the
  drain itself, not in a later `Promise.finally()`, so an edit enqueued as the
  drain finishes is not stranded (the drain-completion race). The draft adopts
  the saved value through the binding's refresh of the authoritative read
  (rule 3).

A save binding that resolves `null` reports a write that did not land, so
nothing is marked saved and the outcome is left unchanged: neither saved nor
failed.

**Identity scoping.** A save that completes for a no-longer-current identity
(or after unmount) marks nothing saved, changes no field and sets no status.
The saving indicator reflects only the current identity.

**Status model** (`EditorStatus`): `loading`, `loadError`, `saving`, `dirty`,
`validation` (the first field message in declaration order, else the record
message), `outcome` (`none`, `saved`, or `failed` with `error`), `canSave`
(hydrated, not loading or saving, dirty and valid) and `canDiscard` (hydrated,
not loading or saving, and dirty). Editing or discarding clears the outcome. The
lifecycle supplies states; the surface supplies wording.

**Save errors.** `saveErrorMessage(error)` returns an `ApiError`'s string
`detail`, else its 422 list of `msg` entries joined with "; ", else the error's
own message.

The defect history lives next to the code it shaped: ticket #1372 (a form
mounted before its value loaded saved a stale empty prompt) in
`draftTracking.ts`, and the drain-completion race in `saveSequencing.ts`.

#### Entry points

Everything is exported only from
[`shared/editorLifecycle/index.ts`](../../studio/src/shared/editorLifecycle/index.ts).

| Export | Purpose |
| --- | --- |
| `useEditorLifecycle(options)` | The lifecycle hook. Options: `identity`; `authoritative` (`undefined` while not hydrated); `equals`; `empty` (the draft shown before hydration); `loading`; `loadError`; `validate(draft)`; `mode` (`"commit"` or `"autosave"`); `save` (a `SaveBinding`); optional `savedDraft` mapping an autosave input back to the draft it represents. Returns `draft`, `edit` (value or updater), `discard`, `save(input?)` (never rejects; failures land in `status`) and `status`. |
| `DescriptorEditor` | A full ordinary-setting editor from an `EditorDefinition`: status line, fields and, in commit mode, Discard plus Save (accessible name `saveLabel`, text "Save changes" or "Saving…"). Autosave saves on checkbox change and when a text field is left, and shows "Applying…". Fields are disabled while loading, and also while saving when the definition sets `lockWhileSaving`. `focusFirstField` focuses the first control once loading has finished. |
| `DescriptorFields` | The declared fields only, for surfaces that lay out their own buttons. |
| `validateDraft(definition, draft)` | The first field message in declaration order, else the record message, else `null`. |
| `saveErrorMessage(error)` | The actionable message for a failed save (above). |
| `EditorDefinition` | `fields`, record-level `validate`, `equals`, `empty`, `saveLabel`, `messages`, and optional `lockWhileSaving` (fields read-only during a save; by default an edit made during a save stays pending). |
| `FieldDescriptor` | `TextFieldDescriptor` (`kind: "text" \| "multiline"`, `maxCharacters`, `counter`, `placeholder`, `rows`, `monospace`, `validate(value, draft)`) or `CheckboxFieldDescriptor` (`kind: "checkbox"`, `validate(value, draft)`). Both take `key`, `label` (the accessible name), and optional `heading` and `description`. |
| `EditorMessages` | `saved`, `loadFailed`, and an optional fixed `saveFailed` (defaults to `saveErrorMessage`). |
| `SaveBinding` | `(input) => Promise<saved \| null>`: resolves with the authoritative saved value, or `null` when the write did not land. |

Types `EditorLifecycle`, `EditorLifecycleOptions`, `EditorStatus`, `SaveMode`,
`SaveOutcome`, `DraftUpdate` and `ValidationMessage` are exported too.

**Adopters.**

- **Conversations settings** (commit, CODING-2920):
  [`InstantSettingsPanel.tsx`](../../studio/src/features/settings/instant/InstantSettingsPanel.tsx),
  in the Settings modal (with its heading) and the Conversation configuration
  overlay (without it, and with `focusFirstField`). The starter prompt is the
  one descriptor in
  [`starterPromptEditor.ts`](../../studio/src/features/settings/instant/starterPromptEditor.ts):
  multi-line, 8,000 characters with the counter, 8 rows, monospace, and
  `lockWhileSaving`, so the prompt stays disabled during a save as before. The
  identity is the one host setting, `instant_launch`. The authoritative value
  comes from
  [`useInstantLaunchSettingQuery`](../../studio/src/features/settings/instant/instantLaunchSettingQuery.ts),
  an Apollo watched read of `LoadInstantLaunchSetting` decoded with the existing
  rules (missing or malformed is an empty prompt and no auto-close). A failed
  read reports "Conversation settings could not be loaded." and leaves an
  empty, saveable prompt, as before. The save binding runs the declared
  mutation
  [`instantLaunchSettingUpdate`](../../studio/src/features/settings/instant/instantLaunchSettingUpdate.ts)
  with the draft's prompt and the stored auto-close unchanged. The setting type
  has no `id`, so the declaration's commit effect (`membership`) writes the
  authoritative response into the read; no type policy is added, because one
  would also affect keybinding settings. That is the panel's only write path;
  it no longer uses the runtime settings routes. Auto-close has no control.
  Leaving the tab or closing Settings drops the draft without saving.
- Launch configuration (autosave) and Model configuration (commit through the Settings commit bar) use the shared setting editor lifecycle. Launch fields and candidate validation live in [`launchBindingEditorFields`](../../studio/src/features/workflows/internal/launchBindingEditorFields.ts); the published binding write is [`launchBindingUpsert`](../../studio/src/features/workflows/internal/launchBindingUpsert.ts).

#### Declare an ordinary setting

Declare the draft and its definition; there is no lifecycle code to write
(modeled on the test fixture):

```ts
import type { EditorDefinition } from "../../shared/editorLifecycle";

export interface DigestSetting {
  title: string;
  shared: boolean;
}

export const digestSettingEditor: EditorDefinition<DigestSetting> = {
  fields: [
    {
      key: "title",
      kind: "text",
      label: "Digest title",
      maxCharacters: 40,
      counter: true,
      validate: (title) => {
        if (!title.trim()) return "A digest title is required.";
        return title.trim().length < 3
          ? "A digest title needs at least 3 characters."
          : null;
      },
    },
    { key: "shared", kind: "checkbox", label: "Share digest with the team" },
  ],
  validate: (digest) =>
    digest.shared && digest.title.trim().toLowerCase() === "private"
      ? "A shared digest cannot be titled “private”."
      : null,
  equals: (a, b) => a.title === b.title && a.shared === b.shared,
  empty: { title: "", shared: false },
  saveLabel: "Save digest settings",
  messages: {
    saved: "Digest settings saved.",
    loadFailed: "Digest settings could not be loaded.",
  },
};
```

Then render it:

```tsx
<DescriptorEditor
  definition={digestSettingEditor}
  identity={identity}
  authoritative={authoritative}
  loading={loading}
  loadError={loadError}
  mode="commit"
  save={binding}
/>
```

`authoritative`, `loading` and `loadError` come from the feature's Apollo
watched query. `binding` runs the generated mutation, writes its response into
that read, and resolves with it. Conversations settings is the closest working
example: a query hook, one declared mutation whose commit effect writes the
read, and a one-field definition.

Domain-specific editors (the Launch default picker, Stage skills, provider
activation and Codex profiles) stay explicit components. They call
`useEditorLifecycle` directly and use `DescriptorFields` only for ordinary
controls.

#### Test coverage

[`settingsEditorLifecycle.test.tsx`](../../studio/src/test/settingsEditorLifecycle.test.tsx)
renders the test-only harness
[`digestSettingFixture.ts`](../../studio/src/test/digestSettingFixture.ts)
through `DescriptorEditor`. The harness declares a single-line text field with a
required/minimum-length validator, capped at 40 characters with a counter, a checkbox and a record-level
validator. A host stands in for the Apollo read with a stub authoritative value
and a stub save binding; deferred promises drive the timing. The cases cover:

- rendering every declared field with its accessible name;
- dirty tracking, with Save and Discard enabled only while the draft differs;
- validation blocking save, field message first, then the record message;
- a successful save adopting the authoritative value it returns;
- an edit made during an in-flight save staying dirty;
- a failed save keeping the draft and showing the server's reason;
- discard restoring the current authoritative value;
- an identity switch resetting the draft;
- a late save for the old identity leaving the new one untouched;
- delayed hydration of an editor mounted before its value arrives;
- a failed load reported with the declared wording;
- a binding that resolves `null` reporting nothing saved and keeping the draft;
- a later authoritative change updating a clean draft but not a dirty one;
- autosave serializing a burst and sending the newest value last.

Conversations settings is covered over the desktop GraphQL runtime transport
stub by
[`overhaulConversationSettingsLifecycleAcceptance.test.tsx`](../../studio/src/test/overhaulConversationSettingsLifecycleAcceptance.test.tsx):

- overhaul-880: a delayed read keeps the prompt, Save and Discard disabled
  until it lands, then focuses the prompt in the overlay;
- overhaul-881: a remount within the same Apollo client shows the saved prompt
  from the cached read, with no second read;
- overhaul-882: a save from the overlay updates a clean Settings panel and
  leaves a dirty one alone;
- overhaul-883: the stored auto-close passes through a save unchanged, the
  prompt is disabled while saving, and no auto-close control is rendered;
- overhaul-884: leaving the Conversations tab or closing Settings sends no save.

overhaul-203 and overhaul-313 in
[`overhaulInstantSettingsAcceptance.test.tsx`](../../studio/src/test/overhaulInstantSettingsAcceptance.test.tsx)
are unchanged, as is overhaul-312 in the instant tickets acceptance file.
