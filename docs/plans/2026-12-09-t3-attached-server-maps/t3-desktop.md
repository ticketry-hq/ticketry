T3 CODE DESKTOP 0.1.14: HOW IT RUNS ITS BACKEND (read-only; nothing executed, ~/.t3 untouched, no ports contacted)

Citation key (files inside /Applications/T3 Code (Beta).app/Contents/Resources/app.asar):
D = apps/desktop/dist-electron/main.cjs; under apps/server/dist/: C = binCli-CpNpI2nM.mjs, M = model-DwEZ5ReU.mjs, A = relayTracing-bJAzyxBQ.mjs, S = server-CV2AG1xJ.mjs, W = WorkflowStore-Cp_YRVU4.mjs, R = runtimeLayer-CG43C1Kr.mjs, L = relayTracing-CW1Yd8O8.mjs.
U = pinned runtime client/assets/ConnectionsSettings-9yk8ogrE.js (line:column).

VERIFIED BY READING

1. Start-up
- Port: 3773 is a default, not fixed. T3CODE_PORT if set, else a sequential scan upward from 3773 (D:197361-197411).
- Bind: 127.0.0.1 in the default "local-only" mode; 0.0.0.0 in "network-accessible" (D:177866-177921, D:51226-51230).
- Home: T3CODE_HOME or ~/.t3; state in <home>/userdata (D:53386-53392).
- Launch: Electron-as-node child `bin.mjs --bootstrap-fd 3`; config is one JSON line on fd 3 (mode "desktop", port, host, t3Home, desktopBootstrapToken/Secret) (D:185069-185118, D:183958-183997, C:7354-7457). T3CODE_PORT/MODE/HOST are unset in the child env (D:184802-184848).
- Window sign-in: a per-launch random 32-byte secret held in memory only (D:185250-185318). Token = HMAC over `t3-desktop-bootstrap:${window}`, 12 h windows (D:184445-184470), exchanged at POST /oauth/token for a Bearer (D:167901-167932, D:187196-187273). The server grants administrative scopes, subject "desktop-bootstrap" (A:1820-1827). Nothing reusable is on disk.
- The running server records pid, port, origin in <home>/userdata/server-runtime.json (W:90916, D:185431-185500) and its id in <home>/userdata/environment-id (W:90915).

2. Lifetime
- Quit stops every backend: SIGTERM, 5 s grace + 2 s (D:183805-183815, D:184383-184434, D:197429-197432). The server also exits by itself when its parent pid changes (2 s poll, 5 s grace) (C:11390-11418, C:11462-11473). Closing the window on macOS does not quit (D:160544-160560).
- No tray, login-item or "keep running in background" setting exists in D (grep, zero hits).
- Separate `t3 service install|restart|uninstall|status|protect` (C:8112-8222) installs a launchd LaunchAgent with RunAtLoad + KeepAlive and T3CODE_HOME (L:2641-2652, L:2728). It holds the home lock; the desktop app then shows "This T3 home is unavailable" and quits (D:197450-197499). Its message suggests "set a separate T3CODE_HOME and pair with the running server" (D:185431-185500).

3. Auth
- 18 scopes; the standard client set is all except review:write and relay:configure (M:4332-4430). Policies: desktop-managed-local, loopback-browser, remote-reachable (A:1059-1070).
- Pairing code: 12 characters from `23456789ABCDEFGHJKLMNPQRSTUVWXYZ` (M:4533, A:1707). URL: `<origin>/pair#token=<code>` (A:7293-7299). App link: `t3code://pair?pairingUrl=<url>` (M:51019, M:51060). Default TTL 5 min (A:1691); consumed once (A:1876-1897).
- Exchange: POST /oauth/token, form-urlencoded, grant_type token-exchange, subject_token = code. Returns access_token, token_type Bearer|DPoP, expires_in, scope (M:4467-4484, S:10612-10702). Bearer sessions last 30 days (A:2579); DPoP 1 h, renewable (A:5434-5443).
- `consume` has no auth-policy check, so a pairing code is accepted under desktop-managed-local (A:1820-1907).
- Creating: POST /api/auth/pairing-token needs access:write and cannot delegate a scope the caller lacks (S:10612-10702, M:20132-20183). UI: Settings → Sharing & access → Authorized clients → "Create link", with label and scope picker (U:3:150296, U:2:37455).

4. Add environment
- Accepts address + pairing code, or a pasted full pairing URL that fills both (U:3:170717, D:130015-130050). http/https/ws/wss allowed; a bare host defaults to https (D:129902-129970).
- Flow: GET descriptor → POST /oauth/token → saved bearer profile `bearer:<environmentId>:<origin>` (D:173857-173921).
- A second local server on another port registers if its environmentId differs; an address claiming the desktop's own id is silently ignored (D:173450-173468).

5. Settings
- continueThreadsAfterServerUpdate: server setting, default true (M:23020), per-project override (M:22867-22892, M:22926); false if settings.json fails to decode (W:95692).
- mcpServers: server-wide, "added to every provider session" (M:23140-23141); projects can add, replace or switch (M:11801-11811, M:22930).
- Thread toolOverrides = {mcpServers: name→bool, skills: name→bool}: "a thread switches servers, it never defines one" (M:11825-11834). Set on thread.create (M:16899-16911) or `thread.tool-overrides.set` (M:17027-17033); applied at R:36206-36220, R:71353.

6. Descriptor: GET /.well-known/t3/environment, unauthenticated → environmentId, label, platform{os, arch, machine?}, serverVersion, orchestrationProtocolVersion, databaseMigration, capabilities (M:5417-5426, M:20131).

7. `t3 auth`: pairing create|list|revoke; session issue|list|revoke; connect-device list|approve|revoke (C:8987-9148). All resolve the data home; --base-dir ≡ T3CODE_HOME (C:7502-7505, C:7695-7712). `session issue` mints a bearer straight from the home (A:5955-5972). `t3 pair` finds the live server through server-runtime.json (C:9620-9952).

Pinned runtime: `strings -n 8` on /Users/karthik/.config/ticketry-development/ticketry-main-8d021e55efb2cd5f/chat-host/runtime/versions/0.1.14/t3 shows the same markers (DEFAULT_PORT = 3773, descriptor path, /api/auth/pairing-token, ThreadToolOverrides, continueThreadsAfterServerUpdate default true, auth/pairing/session/connect-device/service commands).

INFERRED
- The desktop-run server is gone whenever the app is quit, so attached ticket chats cannot run then unless the user runs `t3 service`.
- A CLI-issued bearer is honoured by the live server because both read the same home.
- The pinned binary is the same server code as the asar (markers matched, not a full diff).
- A Ticketry MCP server must exist in the user's server-wide or project settings (settings:write) before a thread can switch it on.

UNKNOWNS THE PLAN MUST SETTLE BY EXPERIMENT
1. Whether a live desktop-managed-local server exchanges a pairing code from a non-browser loopback client (Origin/CORS, DPoP).
2. Whether `t3 auth session issue` or `pairing create` succeeds while the desktop app holds the home lock, and whether running the pinned binary against the user's home is safe.
3. Port discovery in practice (server-runtime.json versus probing descriptors from 3773 up), and how the port moves across restarts.
4. Whether a saved bearer survives app restart and app update, and what revocation looks like to Ticketry.
5. Whether threads created by a second client appear live in the desktop and phone lists.
6. Side effects of adding Ticketry's MCP server to the user's settings on their other threads.
7. Version skew once the user's app updates past 0.1.14 (orchestrationProtocolVersion must be 2).