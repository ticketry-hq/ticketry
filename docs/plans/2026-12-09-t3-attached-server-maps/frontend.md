MAP: "Chat server: Built-in / My T3 Code server" surfaces. Paths are relative to /Users/karthik/merge_conflicts/ticketry-main. Read-only; nothing was run.

Path correction: `studio/src-tauri/src` holds only lib.rs and main.rs. The commands live in `studio/src-tauri/crates/app/ticketry-desktop/src/agent_chat/` (below "DT/") and `studio/src-tauri/crates/execution/ticketry-chat-host/src/` (below "CH/"). Frontend prefix "S/" = `studio/src`.

VERIFIED BY READING

(1) "Chat host" panel
- There is no Settings > Chat host section. It is an h3 "Chat host" under Settings > Conversations (section id `instant`): S/features/settings/instant/InstantSettingsPanel.tsx:69, S/features/agent-chat/ChatHostInstallPanel.tsx:87, S/features/studio/modals/SettingsModal.tsx:116-118.
- Install states and strings are all in S/features/agent-chat/chatHostInstallCopy.ts:
  - checking: "Checking the chat host…" after 1 s (:101-102)
  - unsupported: panel hidden (ChatHostInstallPanel.tsx:53)
  - external: sentence naming TICKETRY_T3_EXECUTABLE (:98-99)
  - notOwned (:95-96)
  - notInstalled: "Chat runs in T3 Code {v}, a one-time {N} MB download from GitHub." with "Download chat host (N MB)" and "Install from a file…" (:216-217); paused, "Resume download" (:210-214); "Finish installing" (:205-208)
  - updateNeeded (:219-223); downloading, Cancel (:224-232); retrying (:234-242); verifying "Checking the download…" (:244-247); unpacking "Installing — n of m files" (:248-253)
  - installed: "Chat host installed (T3 Code v)." (:255-256); damaged, Reinstall (:257-260); failed by reason (:133-183); refusals (:104-110)
- Host line under installed/external: "Chat host ready" (S/features/agent-chat/ChatHostLine.tsx:15), otherwise the S/features/agent-chat/chatTabStates.ts views:
  - "Starting the chat host…" (:130-134)
  - "Ticketry could not reach the chat host. Restart it, or restart Ticketry." with "Restart chat host" (:141-158)
  - "Chat host is not responding. The agent may still be running." (:102-106)
  - "Chat host version does not match: found X, expected Y. Install the expected T3 build and restart Ticketry." (:233-242)
  - failure reasons, including homeInUse "another T3 Code server is using this profile's chat home" (S/features/agent-chat/chatHostFailure.ts:21-54)
- Commands: `agent_chat_host_install_status|install|install_cancel|install_from_file|reinstall` (DT/install_commands.rs:74-136), answering a status or `{refused: unsupported|external|notOwned|busy}` (:24-29).
- Events: `chat-host-install`; `chat-host-status` with payload `{state,reason,found,expected}` (CH/host_status.rs:71-87).
- There is no host-status read: the page infers it from `agent_chat_endpoint` (S/runtime/desktopAgentChat.ts:26-52).
- `agent_chat_host_restart` (DT/commands.rs:91-106).
- A new command must also be added to: S/runtime/desktopRuntime.ts:38-45,61-63; studio/src-tauri/build.rs:60-67; studio/src-tauri/capabilities/studio-main.json:59-62; studio/src-tauri/crates/app/ticketry-desktop/src/desktop/run.rs:65-83; the stubs in DT/unavailable.rs:104,113,170; S/runtime/contract.ts:254-291.

(2) Preference storage today
- Default host is in the `app_settings` row, scope `host`, key `instant_launch`, JSON `{initial_prompt, auto_close, default_host}`, allowlist `terminal|t3_thread` (studio/src-tauri/crates/config/ticketry-settings/src/instant_launch.rs:9-28).
- GraphQL: `instant_launch_setting` and `update_instant_launch_setting` (S/features/settings/operations/instantLaunch.graphql:1-42), a restricted mutation (…/ticketry-settings/src/app_setting/views/update_instant_launch/mod.rs:23-60) registered in views/mod.rs:7-11.
- Frontend: decode in S/features/settings/instantLaunchSettings.ts:21-41; cache write-back in S/features/settings/instant/instantLaunchSettingUpdate.ts:39-48; non-hook read in defaultHostRead.ts:12-21.
- Rust read: `instant_launch::load(db)` (instant_launch.rs:86-91).
- Single-key sibling pattern: global_mcp_setup.rs:13-14.
- Non-database precedent: `<data dir>/chat-host/phone-route.json`, mode 0600 (CH/phone_route.rs:1-8).
- The chat host source is decided once per launch, synchronously, from environment variables and record files only (CH/chat_host_executable.rs:1-13,43-49). Startup does hold a database handle (…/desktop/chat_host_startup.rs:31-37,48).
- `DevelopmentFile` is an existing "attach to a running T3, no supervisor" source (CH/chat_host_executable.rs:32-33, CH/dev_endpoint.rs:1-17).

(3) Host-state surfaces and the shared view-model
- Stores: `chatHostStatusStore` (S/features/agent-chat/chatHostStatus.ts:30-33) and `chatHostInstallStore` (chatHostInstall.ts:20-23).
- Shared functions: `hostedChatTabState` and `chatTabStateView` (chatTabStates.ts:201-281), `installBlocksChat` and `useChatOffered` (chatHostInstall.ts:113-146), `chatTabInstallView`, `installCopyFor`. All are exported from S/features/agent-chat/index.ts:16-42.
- Consumers:
  - Chat tab body: ChatTabBody.tsx:59,190-199
  - Phone panel: S/features/phone-pairing/PhonePairingPanel.tsx:155-164, PhoneHostBlock.tsx:43-55, PhoneUnavailable.tsx:38-45
  - Default host notes: DefaultHostControl.tsx:23-29,161-162,199-203
  - Composer: S/features/conversations/composer/ComposerHostSelect.tsx:8,61-66
  - Run host menu and chip: S/features/agents/run-host/runHostOverrideModel.ts:6-7,39-65, runHostChipModel.ts:41-55, RunHostMenu.tsx:93,168
  - S/features/agents/launch-refusal/chatRefusalToast.ts:65; S/features/studio/modals/PlanFeature.tsx:191

(4) Phone panel parts that assume Ticketry's own server
- Pairing: the CLI runs `auth pairing create` with scopes orchestration:read and orchestration:operate, label `ticketry-phone`, 5 minutes (CH/phone_pairing.rs:74-76).
- Devices: `auth session list`, filtered to label `ticketry-phone`; revoke acts only on listed ones (CH/phone_devices.rs:61-107).
- Route: the Tailscale commands hard-code the sidecar port (DT/phone_payloads.rs:41-52). The address check compares against the sidecar's own environment id, so anything else is "otherServer" (CH/phone_address_check.rs:45-61).
- T3 Connect: the status read is read-only (CH/t3_connect_status.rs:1-5). The steps print `T3CODE_HOME=<sidecar home> <pinned t3> connect login|link` (S/features/phone-pairing/phoneRouteGuide.ts:16-19,67-82).
- "Restart chat host" (T3ConnectRoute.tsx:91-118) calls the restart that stops the sidecar and, over a version mismatch, replaces the server (DT/commands.rs:91-93). Its confirm says "Running chat turns and pending approvals end." (phonePairingCopy.ts:61).
- Every phone command requires the supervisor and otherwise answers `noChatHost.<reason>` (DT/phone_commands.rs:35-54).
- The overview exposes `sidecarPort` and `connectGuide.executable/t3Home` (S/runtime/phoneAccess.ts:73-87).
- The copy says "this Mac's chat host" throughout (phonePairingCopy.ts:10,75,124-126).

(5) Feature-map format
- Entry contract: docs/feature-map/README.md:139-151. `Editions:` sits directly after `Surfaces:` (:171-183), e.g. `Editions: pocock, core` (docs/feature-map/agent-chat.md:6).
- Table columns: `| Sub-feature | Success | Cancel | Error | Empty | Entry points | Persistence |` (README.md:216-217).
- Cells hold `@case-<id>` tags or `n/a:` / `desktop-only:` / `manual:` plus a reason (:219-226).
- One literal, globally unique `@case-` tag per test, inside `featureSuite("<id>", …)` (:228-239).
- Drift check: `bun run --cwd studio test:e2e:features --check` (:262-263).
- Example row (docs/feature-map/settings.md:83): `| settings-default-host | @case-settings-default-host-save | n/a: Each choice saves at once, with no cancel step. | @case-settings-default-host-error | @case-settings-default-host-save | @case-settings-default-host-save @case-settings-default-host-error | @case-settings-default-host-save |`
- Sub-feature ids are backticked in settings.md:13-14 and phone-pairing.md:10-15, and bare in agent-chat.md:10-18.
- Suites: studio/e2e/features/agent-chat.spec.ts (:105-372), phone-pairing.spec.ts (:21,:30), settings.spec.ts (:714,:784,:788,:792), plus conversations, ticket-chat-runs and startup-and-service-health. Shared bodies: studio/e2e/chat-host-support.ts and chat-host-install-support.ts.
- The browser reaches no supervised-host cell (phone-pairing.md:52).

(6) Reusable UI
- Radio: `SegmentedControl` (S/shared/ui/SegmentedControl.tsx:33-42; the only radiogroup in the app), used at DefaultHostControl.tsx:177-185 and PhoneRouteSection.tsx:69-75.
- Field plus Save form: `SETTINGS_FIELD_CLASS` with `aria-invalid`/`aria-describedby` (PhoneAddressRoute.tsx:106-137).
- Verdict lines: `PhoneStatusText` and `PhoneBusyText` (PhoneStatusMarks.tsx:19-58; used at PhoneAddressRoute.tsx:80-97); `SettingsStatusLine` (S/shared/ui/SettingsPrimitives.tsx:55-70; used at DefaultHostControl.tsx:143,205); `LiveStatusText` (ChatHostInstallPanel.tsx:98).
- Others: `settingsButtonClass`; `ConfirmStrip` (PairedPhoneList.tsx:106-116); `CopyCommand` (PhoneAddressRoute.tsx:155); `useInstallFocus`.

INFERRED
- The preference fits either a new field in `instant_launch` or a new host-scope key. A new key needs its own restricted mutation and a registry entry. Because source resolution is synchronous and has no database access, a file beside phone-route.json is the smaller change.
- The existing `external` install state already hides install actions, but its copy names environment variables, so a new state or new copy is needed.
- On the user's server: a pairing code grants operate access over all their threads; version-mismatch, homeInUse and Restart copy and actions are wrong; the Tailscale and Connect guides point at the wrong port, home and binary.
- There is no secret-entry input anywhere (grep for `type="password"` found none), so a pairing-code field is new.
- PhoneStatusText, ConfirmStrip and CopyCommand live in features/phone-pairing; reusing them from Settings > Conversations means importing across features or moving them.

UNKNOWNS THE PLAN MUST SETTLE BY EXPERIMENT
1. How Ticketry obtains a bearer session on the user's server (pairing code or CLI), and whether the 0.1.14 CLI may be run against a foreign home.
2. Which T3 versions and protocols the user's desktop app runs versus the pin, and what a version mismatch should do when attached.
3. Whether the supervisor, watcher and phone commands can run with a non-owned host, or whether a DevelopmentFile-like path with no supervisor is the base.
4. Whether the preference can change without restarting Ticketry, given the source is decided once per launch.
5. The user's server origin and port, and how it is discovered without reading ~/.t3.
6. Whether the `ticketry-phone` label filter and session revoke are safe on a shared session store.
7. What happens to live built-in chats and the run-to-thread mapping when the mode is switched.