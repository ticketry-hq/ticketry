# Can Ticketry ride on T3 Code's connections? (`t3@0.1.14`, `d0773a65`)

Research report from a delegated agent, 2026-12-09. Nothing was run. Labels: **[S]** read in source, **[D]** docs only, **[I]** inferred. Paths are relative to the T3 Code repository (github.com/pingdotgg/t3code) at commit `d0773a6540ff5095c0713b32a2dfeca3b8823815`. Read [`t3-multi-device-facts.md`](t3-multi-device-facts.md) first.

## 1. General-purpose channel

**There is one: the preview tunnel.** It is on B's own HTTP listener, not on the peer link.

- **What it is [S]:** `GET /api/preview/tunnel?port=N` upgrades to a WebSocket that carries one raw TCP connection to `127.0.0.1:N` (then `::1`) on the host (`apps/server/src/preview/PreviewTunnel.ts:1-2,22,103-120,163-199`).
- **Who may call it [S]:** a client session on B with `terminal:operate` (`PreviewTunnel.ts:175`, `apps/server/src/auth/http.ts:168-190`). It authenticates by cookie, bearer header or a `wsTicket` from `POST /api/auth/websocket-ticket/:use` (`packages/contracts/src/environmentHttp.ts:616-623`).
- **Who may not [S]:** link and outside `/mcp` sessions are refused everywhere but `/mcp` (`apps/server/src/auth/EnvironmentAuth.ts:723-730,850,1595`). A's server relays no tunnel.
- **Limits [S]:**
  - It is on by default (`packages/contracts/src/settings.ts:1473`); a host setting or managed policy turns it off (`managedPolicy.ts:239-244`).
  - It refuses T3's own port (`PreviewTunnel.ts:112-114`).
  - It is two-way, binary and long-lived, with 1 MiB send backpressure (`:129`).
  - It closes when the session is revoked or the tunnel is switched off (`:185-197`).
  - No server-side cap on connections or bytes was found; the 64-connection cap is in the desktop client (`apps/desktop/src/preview/LoopbackTunnel.ts:37`).
- **T3 Connect:**
  - **[D]** The managed tunnel exposes only the T3 server's own loopback origin (`docs/internals/06_t3-connect.md:43-44`).
  - **[S, comments]** The tunnel route is served through it (`PreviewTunnel.ts:206-207`), with a ~100 s idle drop (`apps/server/src/peer/PeerForwarding.ts:32`).
- **Terminals [S]:** `terminal.open|attach|write` need `terminal:operate` on B (`apps/server/src/auth/RpcAuthorization.ts:234-237`). They give a shell with a chosen `cwd` and `env`, at most 65,536 characters per write (`packages/contracts/src/terminal.ts:246-283`). They are not forwarded over a link, and no MCP tool opens a terminal. **[I]** A PTY is not binary-clean.
- **Not general:**
  - Streamed tabs are Chromium screencast frames (`preview/ServerBrowser.ts:2,110-111`, header only).
  - `/mcp/up/<name>` relays only an agent thread's bearer to HTTP MCP upstreams (`mcp/McpGatewayHttp.ts:1-4,129-148`).
  - `mcpApps.callTool` is bound to a thread item (`packages/contracts/src/mcpApps.ts:5-15`, contract only).
  - The device hub proxy allows fixed paths only (`device/DeviceHubProxy.ts:2-3,40`).
  - SSH port forwarding is desktop-app only **[D]** (`docs/user/remote-access.md:43-45,54`).

## 2. Through the peer link

**Rule [S]:** a tool whose parameters take `environmentId` is re-sent to B as the same call (`apps/server/src/mcp/McpToolAccess.ts:431-439,487-499`).

**Forwarded tools [S]:**

- Environment: `t3_environment_read`, `t3_environment_preferences_update`, `t3_mcp_servers_read`, `t3_mcp_server_update` (`toolkits/environment/tools.ts:72-144`).
- Projects: `t3_project_list|read|create|update|delete|clone`, `t3_thread_launch` (`toolkits/project/tools.ts:63-140`).
- Threads: `t3_thread_list|read|send|wait|interrupt|update|configure|organize|search|transfer`, `t3_queue`, `t3_pending_request`, `t3_workflow_stop`, `orchestrator_capabilities` (`toolkits/thread/tools.ts:38-229`, `packages/contracts/src/orchestratorMcp.ts:363-651`).
- Other: scheduled-task tools (`orchestratorMcp.ts:826-1075`), `t3_worktree_list` (`toolkits/worktree/tools.ts:67`), and the pull-request link, guide, list and create tools (`toolkits/pullRequests/tools.ts:65-714`).
- Separate paths: `delegate_task` and `t3_thread_handoff`.
- Link-only HTTP routes: thread stream, history and item (`packages/contracts/src/peerLink.ts:111-114`) and client pairing (`apps/server/src/peer/http.ts:22-25`).

**Opaque payloads: no.** None of these runs a command, reads or writes a file, or calls a named MCP server on B. A forwarded launch cannot carry attachments (`PeerForwarding.ts:186-192`).

**Least indirect path to `ticketry` on B [I]:** register it with `t3_mcp_server_update{environmentId}`, then launch or message a thread on B whose agent calls it. That puts a model in the loop, with messages of at most 120,000 characters (`project/tools.ts:160`), so it is not a data channel.

## 3. Reaching B as a client of A

- **Scope [S]:** `peerLinks.pairClient` needs `access:write` on A (`packages/contracts/src/clientRpcPermissions.ts:108`).
- **Returns [S]:** `{type:"credential", environmentId, label, urls, credential, expiresAt}`, or `unsupported` with reason `link_access|version|refused|unreachable` (`peerLink.ts:186-217`).
- **How it is minted [S]:** A's server asks B over the link. B mints a one-time pairing with a 3-minute life, carrying the caller's scopes cut to the standard client set, which includes `terminal:operate` (`apps/server/src/peer/PeerClientPairing.ts:28,136-150`, `packages/contracts/src/auth.ts:156-173`).
- **Conditions [S]:** the link is full-access, Linked environments is on, and no policy ceiling sits below full access (`PeerClientPairing.ts:99-118`).
- **Use by a non-T3 program [I]:** redeem it at B's `POST /oauth/token`, then use B's HTTP, `/ws` and tunnel directly.
- **Network path [S]:** `urls` are the addresses A's server linked B at, and "the client tries them itself" (`peerLink.ts:15-16,181-182`). Nothing goes through A.
- **`pairLink` [S]:** returns a link pairing code instead (`PeerClientPairing.ts:122-133`).

## 4. Showing B's chat and terminals on A

- **Through A [S]:** `peerLinks.subscribeThread|threadHistoryPage|threadItem` (`orchestration:read`, `RpcAuthorization.ts:113-115`) relay B's stream item by item (`apps/server/src/peer/PeerThreadRelay.ts:38-42`).
- **What that forbids [D]:** it is read-only, and files, images and HTML renders stay on B (`remote-access.md:86`). **[S]** There is no client write RPC and no terminal relay through A.
- **Writable [S]:** "Connect to interact" calls `pairClient`, pairs the web client with B, and the thread opens there (`apps/web/src/state/linkedThreadView.ts:184-189,198-247`).
- **For a web view [I]:** A's T3 page can show B's thread writable once that page holds its own connection to B, so the web view must reach B's address. It need not load B's origin.

## 5. Launching on B

**Through the link:**

- **[S]** A client session is not accepted on `/mcp` (`EnvironmentAuth.ts:1669-1672`), so Ticketry needs a separate full-access MCP OAuth sign-in on A.
- **[S]** Calls, each with `environmentId`: `t3_project_list`, `t3_worktree_list`, `orchestrator_capabilities`, then `t3_thread_launch{projectId, workspaceStrategy:{type:"existing_worktree", worktreePath}, modelSelection, runtimeMode, message}` (`project/tools.ts:135-160`, `packages/contracts/src/orchestrationV2.ts:858-870`).

**Direct alternative [S]:** a session on B and `orchestration.launchThread` (`orchestrationV2.ts:4369-4389`, scope `orchestration:operate`).

**MCP server:** it must be in B's settings first, because the launch has no MCP field. A full-access link can register it remotely with `t3_mcp_server_update{environmentId,name,server}` **[S]** (`McpToolAccess.ts:360-389`, `apps/server/src/mcp/linkOrigin.ts:10-15,58-63`). A stdio command must exist on B.

## 6. Events

- **On B directly [S]:** `orchestration.subscribeShell|subscribeThread` (`orchestrationV2.ts:4318-4319`).
- **MCP events [S]:** poll, stream or webhook for `thread.run_settled`, `thread.needs_input` and others, with 1,000 buffered (`apps/server/src/milestones/MilestoneEvents.ts:23,53-65`). Webhooks go to public addresses only (`mcp/McpHttpServer.ts:1875`).
- **About B through A:**
  - **[S]** The only live stream is per-thread `peerLinks.subscribeThread`; `t3_thread_wait` runs in pieces of at most 45 s (`PeerForwarding.ts:33-34`).
  - **[S]** Link status is worked out when listed (`peerLink.ts:25`), so reachability is polled.
  - **[I]** A's MCP events are local only; no link handling was found in them.

## Verdict

**(a) Sync on T3 alone:** no over the peer link, which carries only T3's own tool calls. Yes over B's T3 listener: `peerLinks.pairClient`, then a client session on B, then `/api/preview/tunnel?port=<Ticketry's loopback port>`. One connection is two-way; it needs keepalives under T3 Connect.

**(b) What T3 already covers:**

- **Launch on B:** covered, including a chosen worktree, provider and model, and remote MCP registration.
- **Live window:** chat is read-only through A and writable after pairing with B. Terminals need the direct session on B.
- **Sync:** transport only.

**(c) Smallest addition:** a loopback-only TCP listener in Ticketry on B with its own authentication, since any `terminal:operate` client of B can dial it; today Ticketry's MCP listener is a Unix socket. It also needs:

- a full-access link;
- `access:write` on Ticketry's session on A;
- the preview tunnel left on;
- B's T3 address reachable from A.

**[I]** The only no-listener option is running the stdio bridge inside a T3 terminal, which is fragile.

## Not found

- Any relay of the tunnel or of terminals through A.
- Server-side rate or connection limits on the tunnel.
- The SSH forwarding code and the `server.updateSettings` input (not read).
- Whether redeeming the pairing needs DPoP for a non-browser client.
