Paths: `S/` = studio/src-tauri/crates/execution/ticketry-chat-host/src/. Read-only; nothing under ~/.t3 touched, nothing run.

VERIFIED BY READING

Writes
1. Global setting: `server.updateSettings {continueThreadsAfterServerUpdate:false}` at every bring-up; a failed patch keeps the host out of Ready (S/settings_patch.rs:14-22; S/host_bring_up.rs:127-133,232-244).
2. Global `mcpServers["ticketry-r<n>"]`: registered `enabled:false`, stdio `ticketry-hook mcp --data-dir <dir> --agent-run-id <run>`, sensitive env `TICKETRY_MCP_AUTHORIZATION`; removal sets the key to null (S/run_servers.rs:134-144,186-190; S/run_grant.rs:41-43,166). `<n>` is the AUTOINCREMENT `seq` of `t3_run_servers` in Ticketry's own DB (S/run_servers.rs:91-102; studio/src-tauri/crates/worktracking/ticketry-runs/src/persistence/chat_journal_schema.rs:59-66). The name carries no data-directory or install identity (S/run_servers.rs:25).
3. Projects: lists all (`GET /api/projects`), matches on `workspaceRoot` alone, so a user's existing project for that folder is reused; otherwise `project.create`, id = sha256("ticketry-t3-project", environment id, root), title = folder name (S/t3_project.rs:42-49,69-84,87-99,102-129). Never updated or deleted.
4. Threads: Conversation = `orchestration.launchThread`, title "Ticketry chat", approval-required (S/launch_send.rs:152-166). Ticket = `thread.create`, title "<key> · <state>", `runtimeMode auto`, `toolOverrides.mcpServers{ticketry-rN:true}`, then `message.dispatch` with a preamble naming the server (S/orchestration_commands.rs:117-136,156-176; S/ticket_launch_payloads.rs:24-46; S/run_tools_preamble.rs:5-10). Thread id is a bare UUIDv4 (S/launch_participant.rs:139); only command/message ids carry `ticketry-*` (S/launch_participant.rs:111-113,195-199). Follow-ups dispatch to the run's thread (S/follow_up_delivery.rs:64-66,92; S/launch_recovery_follow_ups.rs:73-92).
5. Cleanup: `run.interrupt` (reason `ticketry_cleanup` / `ticketry_folder_mismatch`), `thread.tool-overrides.set{rN:false}`, settings removal (S/run_interrupt.rs:31-50; S/run_cleanup.rs:198-215). `thread.archive` / `thread.delete` are never built (S/orchestration_commands.rs:8-9; S/run_cleanup.rs:15-16).
6. Auth store, through the CLI against the home (`T3CODE_HOME`, `--base-dir`; S/sidecar_process.rs:83-91): sessions labelled `ticketry-chat-host` issued and revoked (S/auth_session.rs:29,40-55,134-150,165); pairings labelled `ticketry-chat` (S/chat_endpoint.rs:160-168) and `ticketry-phone` (S/phone_pairing.rs:74-92,144); phone sessions listed and revoked by label only (S/phone_devices.rs:62,69,100). One websocket ticket per connect (S/ws_ticket.rs:4-6).
7. Process and home: creates the home folder (S/sidecar_process.rs:101-104), spawns `serve` (:140), and signals the recorded pid when unresponsive, on a mismatch Retry, or for an older managed version (S/supervisor.rs:322-359).

Server-global reads: the full shell snapshot, every thread live and archived (S/shell_snapshot.rs:38-58,61-98); full `server.getSettings`, only `mcpServers` keys parsed, nothing written back (S/run_servers.rs:204-215,244-248). Per-thread snapshots only for ids in `agent_runs` (S/t3_watch_store.rs:33-35).

(a) Own threads are known only by `agent_runs.t3_thread_id` + `t3_environment_id` (S/run_threads.rs:10-23). Nothing archives, deletes or retitles. Cleanup does interrupt "children": every shell thread whose overrides enable the run's server name, plus `orchestration.getThreadFamily` of the run thread (S/child_threads.rs:48-50,61-70; S/run_cleanup.rs:85-88,133-158). Reconcile changes settings only: every key matching `ticketry-r\d+` that the local table lacks, or whose run ended, is removed (S/run_servers.rs:70-74,254-281,299-306), on each Ready and every 60 s (S/launch_recovery.rs:38,93-99,115).
(c) Two: `continueThreadsAfterServerUpdate`, and `mcpServers` entries. Servers are already switched on per thread; the registration carrying the grant is global.
(d) Only `<home>/userdata/server-runtime.json` and `<home>/userdata/environment-id`, for adoption, health and kill identity (S/runtime_record.rs:63-72,120-140; S/host_config.rs:228-229). No thread or settings store is read from disk.
(e) S/launch_recovery.rs:141-149 returns before reconcile when the shell is unreadable, so `names` stays clear (also cleared off Ready, :89-92); S/run_servers.rs:82-87 then refuses allocation `ChatHostUnavailable`; gate at S/launch_service.rs:159-160, used at studio/src-tauri/crates/execution/ticketry-terminal/src/terminal/launch/chat_ticket_launch.rs:87. Ticket launches only: Conversations allocate nothing (S/launch_participant.rs:161-181). In code "D-3" labels the settings connection (S/settings_access.rs:1-5); the quoted sentence is in neither feature-map file.

INFERRED
- (a) A user's fork of a ticket thread is interrupted at End, repeatedly until idle. A user archiving or deleting a ticket thread ends the run Terminated / Lost (S/run_end.rs:23-29).
- (b) Two data directories both mint `ticketry-r1…`. B's `register` overwrites A's same-named entry. B's reconcile tombstones and removes A's live servers within 60 s. B's cleanup of rN interrupts A's thread that enables rN. Thread-name tombstones (S/run_servers.rs:221-231,282-296) raise B's floor, but reconcile is periodic, so races remain. Projects converge harmlessly. Phone list/revoke crosses installs (shared label).
- Mode switch: watch queries have no environment filter, so runs settled on the old sidecar would 404 on the new server and end Lost (S/watcher.rs:208-226); their pending cleanups still send settings removals (S/run_cleanup.rs:189-215).
- Every CLI, pid and file path assumes Ticketry owns the home.

Unknowns the plan must settle by experiment
1. Whether the user's server passes the 0.1.14 pin and accepts these command shapes.
2. How to obtain sessions (including `settings:write`, `providers:manage`) for a home Ticketry does not own.
3. What an unpatched `continueThreadsAfterServerUpdate` does to live ticket runs; whether any per-thread equivalent exists.
4. Whether an MCP server can be given to one thread without a global `mcpServers` entry.
5. Whether disabled `ticketry-r*` entries show in the user's T3 settings UI or phone.
6. Whether `getThreadFamily` returns user forks, and whether forks copy `toolOverrides`.
7. Shell snapshot time on a large store against the 5 s timeout (S/shell_snapshot.rs:19), since an unreadable shell blocks ticket launches.
8. `workspaceRoot` matching against user projects (symlinks, duplicates).
9. Environment-id and port stability across restarts of the user's desktop app.