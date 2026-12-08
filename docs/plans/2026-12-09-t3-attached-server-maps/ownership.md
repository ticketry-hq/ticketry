Abbreviations: CH/ = studio/src-tauri/crates/execution/ticketry-chat-host/src/ ; DT/ = studio/src-tauri/crates/app/ticketry-desktop/src/ ; ST/ = studio/src-tauri/. Not read: CH/secret.rs (path rule).

VERIFIED BY READING

(1) Config and endpoint choice
- No stored setting; only env vars and install-record files. `ChatHostExecutable::resolve` order: TICKETRY_T3_EXECUTABLE override, installed pin record, TICKETRY_AGENT_CHAT_DEV file, UpdateNeeded, NotInstalled (CH/chat_host_executable.rs:43-80).
- `ChatHostConfig::for_executable` yields a config only for Override/Installed; port = TICKETRY_T3_PORT else 47830 (CH/chat_host_executable.rs:92-110; CH/host_config.rs:26,243-251). Config always holds an executable, `<data-dir>/chat-host`, and origin hard-coded `http://127.0.0.1:<port>` (CH/host_config.rs:69-79,201-208,228-230).
- Supervised vs DevEndpoint is decided once per launch in `AgentChatState::for_data_directory` (DT/agent_chat/state.rs:36-41,66-76), called at builder time (DT/desktop/run.rs:207). `endpoint()` returns the supervisor's endpoint only while Ready (state.rs:130-137).
- Supervisor start: DT/desktop/chat_host_runtime.rs:98-161, gated by DT/desktop/chat_host_startup.rs:42-84, from DT/desktop/rust_runtime_launch.rs:91. Browser adapter: `ChatHostConfig::from_environment` plus TICKETRY_ADAPTER_CHAT_HOST=1 (ST/crates/app/ticketry-dev-tools/src/bin/ticketry_graphql_adapter/chat_recovery.rs:55,68).

(2) ChatEndpoint
- Requires origin, environment_id, public_view, thread_for_run, mint_pairing_token, plus sealed `bearer()`; defaults thread_path, is_on_origin, thread_standing (CH/chat_endpoint.rs:23-68). Sealed: only this crate can implement it (chat_endpoint.rs:8-10).
- Supervised: bearer = session from `t3 auth session issue` (CH/host_bring_up.rs:123-139; CH/auth_session.rs:135-160); pairing = `t3 auth pairing create` against its own home (chat_endpoint.rs:157-172); thread = `agent_runs.t3_thread_id` filtered by `t3_environment_id` (chat_endpoint.rs:150-153; CH/run_threads.rs:10-21).
- Dev: bearer re-read from `bearerTokenFile` per call (chat_endpoint.rs:175-182); pairing = arbitrary argv `pairingCommand` (chat_endpoint.rs:202-204); thread = static JSON map (CH/dev_endpoint.rs:194-196); loopback origin only (dev_endpoint.rs:225-232).
- Views use `dyn ChatEndpoint` (DT/agent_chat/route_guard.rs:162,173; view_builder.rs:46), so a DevEndpoint-shaped third impl would serve views. Launch, watcher, recovery and cleanup do not: `HostAccess` has only `Supervised(Arc<ChatHostSupervisor>)` outside tests (CH/host_access.rs:13-17); `ChatRunHost::new(supervisor,…)` (CH/launch_service.rs:65-75); `SupervisedEndpoint` embeds `ChatHostConfig` (chat_endpoint.rs:80-86); settings sessions are CLI-issued via the supervisor (CH/settings_access.rs:48-52). DevEndpoint cannot launch runs today.

(3) Status states (CH/host_status.rs:8-25,43-56)
- Off: no non-test construction found. Starting: supervisor.rs:67,216. Ready: host_health.rs:74-80. Unreachable: host_health.rs:152; supervisor.rs:245. VersionMismatch: supervisor.rs:274-275, from exact version+protocol+migration check (runtime_record.rs:101-109; pin.rs:83-111).
- Failed reasons: HomeInUse host_bring_up.rs:218; ManagedPolicy :165-166; SignInRefused :126; SpawnFailed :152; SettingsRefused :130-132; ExecutableChanged :199; GaveUp supervisor.rs:263,288.
- Ownership-only: SpawnFailed, ExecutableChanged, HomeInUse, ManagedPolicy, GaveUp (restart count), all of `ChatHostInstallStatus` (CH/install_status.rs:15-43), `SupervisorHold` (CH/supervisor_hold.rs:17-26), `ChatHostAbsence` (DT/desktop/chat_host_runtime.rs:30-36), the mismatch notice "until that server stops" (chat_host_runtime.rs:251-256), and Retry-replaces-server (supervisor.rs:339-359).

(4) Spawn/stop/restart/CLI call sites
- Spawn: `spawn_serve` CH/sidecar_process.rs:135-149, called at host_bring_up.rs:150.
- Stop: `stop_owned` supervisor.rs:255,324; host_bring_up.rs:83 (via SpawnSlot :109,173,179; supervisor.rs:227). `stop_recorded` supervisor.rs:326,343,358. `stop_recorded_chat_host` DT/desktop/chat_host_startup.rs:80,176.
- Restart: DT/desktop/chat_host_runtime.rs:176 (command DT/agent_chat/commands.rs:95-105); chat_host_startup.rs:241,252. Hold: chat_host_startup.rs:222. Shutdown: chat_host_runtime.rs:206.
- CLI (all via `t3_command`: `--base-dir`, `T3CODE_HOME`, sidecar_process.rs:74-98): auth_session.rs:135-168; chat_endpoint.rs:158; phone_pairing.rs:95,132,144; phone_devices.rs:69,100; t3_connect_status.rs:52,138.
- Home files: `server-runtime.json`, `environment-id` (runtime_record.rs:63-72,120-140). Identity and every health poll need the recorded pid alive (runtime_record.rs:83-100; host_health.rs:105-120).
- Server-state writes over RPC: `continueThreadsAfterServerUpdate:false` (settings_patch.rs:14-22); `mcpServers` `ticketry-r<n>` register/remove, and reconcile removing names the table does not know (run_servers.rs:135,156-195,235-238,300); project create (t3_project.rs:1-9).

(5) Stored chat-host settings
- Nothing in the database. Only `<data-dir>/chat-host/phone-route.json` (0600, temp+rename), via `phone_access_read`/`phone_access_save_route` (CH/phone_route.rs:1-8,38-97; DT/agent_chat/phone_commands.rs:116,128; host_config.rs:233-235). Install records: `runtime/versions/<v>.json` (CH/install_layout.rs:1-9).
- General store: `app_settings(scope,key,value,updated_at)` (ST/crates/foundation/ticketry-entities/src/settings/app_settings.rs:7-15); example `host/global_mcp_setup` with a restricted mutation (ST/crates/config/ticketry-settings/src/global_mcp_setup.rs:13-14,57-69; app_setting/views/update_global_mcp_setup/mod.rs:79).

(6) Public API contract
- Test: ST/tests/public_api_boundary_contract.rs:23-80. Reviewed names: ST/tests/fixtures/public-api.txt:75-130 (56 chat-host rows); evidence: ST/tests/fixtures/public-api-evidence.txt:74 onward. `UPDATE_PUBLIC_API` refreshes only when the named set is unchanged (:44-67).
- Tauri command names: ST/tests/public_api/desktop_macro_exports.rs:55-82. Crate exports: CH/lib.rs:121-154.

INFERRED
- Source choice at run.rs:207 is synchronous and reads only env and files; a mode file beside phone-route.json fits, an `app_settings` row may not be readable that early (ordering unverified).
- An attached mode needs a new `HostAccess` variant and a non-CLI bearer source; `SessionLedger` and `PhoneAccess` are bound to `ChatHostConfig`.
- The exact pin check would report an auto-updating user T3 as VersionMismatch.
- Reconcile would delete `ticketry-r*` entries another Ticketry profile wrote to a shared server.

Unknowns the plan must settle by experiment
1. How Ticketry gets a bearer and view pairing token from the user's server without its CLI or home.
2. That server's port/origin (T3 default 3773 per host_config.rs:24-25) and whether it is stable.
3. Its version/protocol/migration against the pin (0.1.14 / 2 / 130).
4. Whether settings:write and providers:manage scopes are obtainable, and the effect of the two settings writes on the user's own threads.
5. Health and identity without a pid or runtime record.
6. Cookie name contains the port (host_config.rs:6-7): collisions between Ticketry's view and the user's desktop session.