# Phase 6 spike results

Stand-in: the pinned T3 0.1.14 binary (scratch copy), started in **`desktop`
mode** by a Node rig that plays T3 Code's desktop app: it stays the server's
parent, writes one bootstrap JSON line on descriptor 3 (`mode: "desktop"`,
port, host `127.0.0.1`, scratch `t3Home`, a static `desktopBootstrapToken`),
and exchanges that token at `POST /oauth/token` for an administrative Bearer.
"Create link" was played with `POST /api/auth/pairing-token` and that Bearer.
Ports 47340 and 47341 only. Every request went through a guard that checks the
listener is a pid recorded in `servers.txt`. Evidence is redacted (secrets,
descriptor `label` and `platform.machine`).

The desktop sign-in policy (`desktop-managed-local`) and the desktop cookie
name (`t3_session_<port>`) **were** exercised.

| Gate | Result | Shown by | Evidence |
| --- | --- | --- | --- |
| G4 | **Passed** | `node rig/g4.mjs 47340 s1`: descriptor read without sign-in; a default link (`{label}` only) exchanged with no `Origin` header for a Bearer with `scope` returned; that Bearer minted a websocket ticket, opened `/ws`, read `/api/orchestration/shell` and `server.getSettings`, added and removed `mcpServers.tk3fa2r1` (disabled, stdio), created a project (`/api/projects/mutate`) and a thread with `toolOverrides.mcpServers.tk3fa2r1 = true`; no message dispatched. | `evidence/g4.ndjson` |
| G5 | **Passed** | `node rig/g5.mjs 47340 s1 <thread>`: the root sign-in minted pairing tokens; Playwright's bundled Chromium (fresh context) opened `<origin>/<env>/<thread>#token=<token>`, signed in (cookie `t3_session_47340`, HttpOnly, Lax), showed the thread title, and the composer accepted typed text (never sent). `GET /` serves the web client (HTML) over HTTP. | `evidence/g5.ndjson` |
| G6 | **Passed** | `node rig/g6.mjs` before and after two restarts of the same home: environment id unchanged, root sign-in still authenticated, shell and RPC work, on the same port (47340) and on another port (47341). A thread made by the root session shows in a second client's (the admin's) shell snapshot. | `evidence/g6.ndjson` |

## Recorded, not gated

| Question | Answer |
| --- | --- |
| Scopes a default link carries | The standard client set: `orchestration:read orchestration:operate settings:write providers:manage environment:maintain preview:operate diagnostics:read terminal:read terminal:operate source-control:write filesystem:read filesystem:write relay:read access:read access:write relay:write` (everything except `relay:configure`). Ticketry needs `orchestration:read`, `orchestration:operate`, `settings:write`, `providers:manage`, and `access:write` for chat-view tokens. |
| Exchange answer | `200 {access_token, issued_token_type, token_type: "Bearer", expires_in: 2592000, scope}`. Request: form-encoded `grant_type=urn:ietf:params:oauth:grant-type:token-exchange`, `subject_token=<code>`, `subject_token_type=urn:t3:params:oauth:token-type:environment-bootstrap`, `requested_token_type=urn:ietf:params:oauth:token-type:access_token`, optional `client_label`. |
| Used, wrong or expired code | `401 {"_tag":"EnvironmentAuthInvalidError","code":"auth_invalid","reason":"invalid_credential"}` (a used code and a wrong code look the same). |
| Chat-view pairing token | `POST /api/auth/pairing-token` with the root Bearer and JSON `{"label":"ticketry-chat-<tag>","scopes":["orchestration:read","orchestration:operate"]}` answers `{id, credential, label, expiresAt}`; lifetime is the server default, 5 minutes (no lifetime field exists in the request). |
| Smallest scope set for a chat view | `["orchestration:read"]` loads the thread and lets text be typed; sending needs `orchestration:operate` (D: `orchestration.dispatchCommand`), so Ticketry asks for read + operate. |
| Cheapest authenticated read | `GET /api/auth/session` with the Bearer: 5 ms; `200 {authenticated, scopes, sessionId, expiresAt, auth:{policy, sessionCookieName}}`. A bad or revoked Bearer answers **`200 {authenticated:false}`, not 401**. |
| 401 after revocation | Websocket ticket and shell answer `401 auth_invalid / invalid_credential` (same body as above). |
| Revoke over HTTP | `POST /api/auth/clients/revoke {"sessionId"}` → `200 {"revoked":true}` for **another** session. Revoking the caller's own session is refused: `403 {"reason":"current_session_revoke_not_allowed"}`. So Ticketry cannot revoke its root session itself. Chat-view session ids are not returned at exchange time; a `subscribeAuthAccess` websocket stream (`access:read`) carries a snapshot of client sessions, not exercised. |
| Renewal | A pairing token minted with the root Bearer and exchanged gives a new 30-day Bearer with the same scope set. Works (follow-up Q18). |
| Delegation | A Bearer cannot mint a link with a scope it lacks (`403 insufficient_scope`); an `orchestration:read`-only Bearer cannot mint links at all (`403`, needs `access:write`) and `server.updateSettings` fails with `EnvironmentAuthorizationError … missing required scope: providers:manage`. |
| `GET /api/auth/session` scopes list | Lists a narrower subset than the exchange's `scope` (7 names); the token still holds the exchange's set (settings writes work). Ticketry checks scopes from the exchange answer. |
| While starting | Right after a restart every route answers `503 {"status":"starting","migration":null}` for about a second. |
| Shell snapshot time | 7–13 ms on a server with one thread (the user's real server will be larger; risk stays open). |
| Stopping a desktop-mode server | After SIGTERM it stops listening at once but the process lingers more than 30 s; it exits within seconds once its parent exits (parent-change watch). |
| Disabled per-run entries in T3's settings page | Not checked in the browser (no settings page was opened). Morning list. |
| Create link copy | The T3 client says: "Settings → Sharing & access → Authorized clients → Create link". The created link's dialog has **Copy link** and **Copy code only**, plus a QR code. The menu path in section 8 is correct. |
| Link forms | Three: direct `http://127.0.0.1:<port>/pair#token=<code>`; app link `t3code://pair?pairingUrl=<url>`; and a **hosted** form `https://<hosted app>/pair?host=<origin>&label=…#token=<code>` (the client's `Ige` parser), chosen per route. Which route **Copy link** uses in local-only mode is not settled from the bundle: morning list. Ticketry accepts all three; for the hosted form it takes the port from the `host` parameter (D10 still applies: only `127.0.0.1:<port>` is contacted). |
