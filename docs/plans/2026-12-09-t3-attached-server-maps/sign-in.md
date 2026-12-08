T3 AUTH MAP (read-only; nothing run, nothing under ~/.t3 touched)
Prefixes: C = studio/src-tauri/crates/execution/ticketry-chat-host/src; D = studio/src-tauri/crates/app/ticketry-desktop/src/agent_chat; P0 = docs/plans/2026-12-07-t3-chat-host-phase0; VW = P0/source-reports/verify_wire-protocol.md; VR = P0/source-reports/verify_recheck-later-commit-facts.md. Doc claims about T3 source are second-hand (reports of T3 code), marked [doc].

VERIFIED BY READING

(1) Own bearer
- Every CLI call = pinned executable + args + `--base-dir <home>`, env cleared, `T3CODE_HOME=<home>` (C/sidecar_process.rs:78-93). Home = `<chat_host_dir>/t3-home` (C/host_config.rs:206-208); origin fixed `http://127.0.0.1:<port>`, default 47830 (C/host_config.rs:26,201-203).
- Bring-up: adopt/spawn → descriptor → pin → `auth session issue --json --ttl --label --scope…` (C/auth_session.rs:135-151; C/host_bring_up.rs:118-126). Output `{sessionId, token}` (C/auth_session.rs:63-68).
- Three scope sets: orchestration:read+operate, 24h; settings:write+providers:manage, 10m; orchestration:read+settings:write+providers:manage, 10m (C/auth_session.rs:40-55).
- Bearer kept in memory only, redacted, zeroed on drop (C/secret.rs:1-10), inside `SupervisedEndpoint` (C/chat_endpoint.rs:80-86).
- Refresh: reissued after 20h, old one revoked with `auth session revoke <id>` (C/host_config.rs:62; C/host_health.rs:158-184; C/auth_session.rs:164-168). Ledger revokes only ids it issued (C/auth_session.rs:170-204).
- Use: `POST /api/auth/websocket-ticket` with bearer + `x-t3-orchestration-protocol` header, fresh ticket per connect (C/ws_ticket.rs:1-7,44-71) → `ws://…/ws?orchestrationProtocol=2&wsTicket=…` (C/ws_ticket.rs:93-99). 401 → AuthExpired (C/ws_ticket.rs:61; C/rpc_connection.rs:141-153).
- HTTP with bearer: `/api/orchestration/threads/<id>`, `/api/orchestration/shell`, `/api/projects`, `/api/projects/mutate` (C/thread_snapshot.rs:224; C/shell_snapshot.rs:47; C/t3_project.rs:164,189).

(2) CLI-against-home vs pure HTTP/WS
- CLI today: session issue/revoke (above); chat-view token `auth pairing create --json --ttl 5m --label ticketry-chat` (C/chat_endpoint.rs:157-172); phone link create/list/revoke (C/phone_pairing.rs:81-94,132,144); `auth session list --json` (C/phone_devices.rs:69); `connect status --json` (C/t3_connect_status.rs:52-55).
- [doc] `session issue` writes the session locally and never calls the running server; only revoke/approve go through it (VW:11,61).
- Also filesystem-bound: identity reads `<home>/userdata/server-runtime.json` and `userdata/environment-id` (C/runtime_record.rs:3-14,68-72,120-141).
- Pure HTTP/WS once a bearer exists: ticket, `/ws` RPC, the GETs above, descriptor (no auth).

(3) Pairing credential over HTTP
- [doc] `POST /api/auth/browser-session` body `{credential}` consumes the one-time credential; reply `{authenticated, scopes, permissions?, sessionMethod:"browser-session-cookie", expiresAt}` — a cookie session, no token in the body (VW:127-129; VR:137-139). `GET /api/auth/session` reports state (VW:142).
- [doc] Cookie is tried before Bearer; ticket mint and `/ws` upgrade only authenticate, no scope; Origin check applies to cookie credentials only, missing Origin allowed (VW:15,38,92-93,112).
- No recorded frame or probe contains `browser-session` (grep of P0/frames, P0/probes: zero hits). Only the web view did it (P0/README.md:397-402).
- Roles: no owner/admin/client role appears anywhere read. Only scopes. [doc] Standard client set: orchestration:read/operate, settings:write, providers:manage, environment:maintain, preview:operate, diagnostics:read, terminal:read/operate, source-control:write, filesystem:read/write, relay:read/write, access:read/write; `--scope` replaces the set (VW:69-70). An optional `permissions` field exists, undescribed (VW:128).
- Needs: launchThread/dispatchCommand → orchestration:operate (VW:24); thread.create and run.interrupt are dispatchCommand payloads (C/orchestration_commands.rs:24,122,188). `server.updateSettings` → settings:write+providers:manage; orchestration session is refused; `server.getSettings` → orchestration:read (C/settings_access.rs:1-5; P0/README.md:232-234). Projects GET read / mutate operate (VW:39).
- Device list/revoke and pairing mint: CLI only in Ticketry; no HTTP/RPC equivalent documented.

(4) Environment id / "my server"
- `GET /.well-known/t3/environment`, unauthenticated [doc: contract only] (C/pin.rs:21,115-130; VW:37). Fields read: environmentId, serverVersion, orchestrationProtocolVersion, databaseMigration (C/pin.rs:36-46).
- Identity predicate: record pid alive, record port == configured port, port answers, descriptor id == home's environment-id file, exact pin match on version/protocol/migration (C/runtime_record.rs:75-111; C/pin.rs:83-111). Mismatch is never adopted. Health polls reuse it (C/host_health.rs:5-7).
- Endpoint env id comes from that descriptor (C/host_bring_up.rs:134-139); run→thread lookup filters by it (C/chat_endpoint.rs:147-153).

(5) Cookie gotchas
- [doc] Name: loopback web `t3_session_<port>_<sha256(stateDir)[0:12]>`; desktop mode `t3_session_<port>`; remote-reachable `t3_session_<sha256(environmentId)[0:12]>` (VR:115-117). Port change orphans sign-ins (VR:119).
- HttpOnly, Path=/, SameSite=Lax, 30 days (VR:123-131).
- Browsers don't scope cookies by port; chat views share one named store; one sign-in covers all (P0/README.md:403-418; D/view_builder.rs:30,79).
- No cookie → redirect to `/pair`, thread lost; `/<env>/<thread>#token=` signs in in place (P0/README.md:397-402; D/view_builder.rs:41-52; D/route_guard.rs:157-168).
- Navigation locked to endpoint origin (D/view_builder.rs:70-72).
- A pairing session inherits the link's label (C/phone_devices.rs:3-5).

(6) Server-wide phone features
- `auth session list --json` returns every session; filtered in Ticketry to label `ticketry-phone` (C/phone_devices.rs:61-87). Revoke lists first, refuses non-phone ids (C/phone_devices.rs:92-107).
- `auth pairing list --json` returns all open links, matched by id (C/phone_pairing.rs:128-136).
- `connect status` reads that home's T3 Connect link (C/t3_connect_status.rs:1-5).
- Panel shows executable path and home (C/phone_access.rs:160-167).

INFERRED
- A non-browser client could exchange a human-made pairing credential at `/api/auth/browser-session`, keep the Set-Cookie, send no Origin, and mint WS tickets — a cookie session, not a bearer. Never exercised.
- Its scopes would be the link's; scopes of links made in T3's desktop UI are unknown.
- access:read/access:write probably gate session/pairing management over the wire (a `subscribeAuthAccess` RPC is named, P0/source-reports/read_wire-protocol.md:133).
- The exact pin would reject a user server on any other version.
- Running the pinned CLI against the user's home would write its auth store directly.

UNKNOWNS THE PLAN MUST SETTLE BY EXPERIMENT
1. Does the cookie-jar exchange work from Rust, and does the ticket mint accept it?
2. Any HTTP/RPC that returns a bearer or mints a pairing credential (for the chat web view) without the CLI.
3. Scopes/`permissions` granted by a desktop-app "pair a device" link; whether they include settings:write+providers:manage.
4. Wire methods for listing/revoking sessions.
5. The user's server origin, port stability and cookie-name mode (desktop vs web).
6. Whether the descriptor is truly unauthenticated on that server.
7. Version/protocol/migration of the user's server versus the pin.
8. How to prove "my server" without reading its home or pid.