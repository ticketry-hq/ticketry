# T3 Code multi-device model at `t3@0.1.14` (`d0773a65`)

Research report from a delegated agent, 2026-12-09. Paths are relative to the T3 Code repository (github.com/pingdotgg/t3code) at commit `d0773a6540ff5095c0713b32a2dfeca3b8823815`. Nothing was run. Labels: **[S]** read in code or contracts, **[D]** read only in that commit's docs, **[I]** inferred.

## 1. Topology

- **[D]** An environment is one running server plus the machine, credentials, workspace and state it owns; a client is a web, desktop or mobile UI connected to it (`docs/internals/00_glossary.md:10-11`).
- **[S]** Each server has its own SQLite file, `statev2.sqlite` (`apps/server/src/config.ts:154`). Projects are environment-local (`00_glossary.md:12`).
- **[D]** Nothing syncs between servers: "work never silently crosses environments" (`docs/internals/05_remote.md:9-11`). "All environments" settings are a client-side bulk edit, "not a … sync promise" (`docs/internals/01_architecture.md:25-28`).
- **[S]** The client does the aggregating: one catalog registration per environment (`packages/client-runtime/src/connection/catalog.ts:82-118`).
- **[D]** The only state outside the machines is on the T3 Connect relay: environment links and, if enabled, thread/project titles, model names and turn status (`docs/user/telemetry.md:32`).

## 2. Client to a remote server

The protocol is always HTTP plus WebSocket `GET /ws` (`apps/server/src/ws.ts:4089-4091`); only the route differs (`05_remote.md:3-5`). **[S]** The catalog kinds are Relay, Bearer and Ssh (`catalog.ts:89-118`), stored on web in IndexedDB `t3code:connection-runtime` (`apps/web/src/connection/storage.ts:50-57`).

- **Direct or LAN [D]:** the host turns on network access (`t3 serve --lan`) and issues a pairing link. The hosted web app needs HTTPS. No third party (`docs/user/remote-access.md:21-26`).
- **Tailscale [D]:** both devices join a tailnet; it supplies only an address, and auth stays with the environment (`remote-access.md:32-37`, `05_remote.md:73`).
- **T3 Connect:** **[D]** a cloud account (Clerk) plus a managed tunnel hostname; the relay brokers credentials but "is not in the data path" (`docs/internals/06_t3-connect.md:3-5`). **[S]** Traffic still crosses a `cloudflared` tunnel (`apps/server/src/cloud/ManagedEndpointRuntime.ts:57-61`).
- **SSH [D]:** desktop app only. It installs a runtime on the host, starts or reuses a server and port-forwards (`remote-access.md:43-45`).

## 3. Sign-in and revocation

- **[S]** Pairing is a one-time token, 5 minutes by default (`apps/server/src/auth/PairingGrantStore.ts:326`). It is minted by `POST /api/auth/pairing-token` (`packages/contracts/src/environmentHttp.ts:631`), `t3 pair` (QR or URL, `apps/server/src/cli/pair.ts:531`) or `t3 auth pairing create` (`apps/server/src/cli/auth.ts:103`), optionally with narrower scopes (`packages/contracts/src/auth.ts:31-71`).
- **[S]** The client exchanges it at `POST /oauth/token` (`environmentHttp.ts:608`) for a Bearer or DPoP session (`auth.ts:247`) that lasts 30 days (`apps/server/src/auth/SessionStore.ts:492`); DPoP sessions renew within that window (`apps/server/src/auth/EnvironmentAuth.ts:95-96`).
- **[S]** Listing and revoking: `subscribeAuthAccess` (`packages/contracts/src/rpc.ts:785`), `POST /api/auth/clients/revoke` and `/pairing-links/revoke` (`environmentHttp.ts:639-647`), `t3 auth session list|revoke` (`cli/auth.ts:328,348`).

## 4. Server to server (peer links)

- **[S]** Machine A signs in to B's `/mcp` as OAuth client `t3code-peer-link` using a pairing code from B; A keeps the token in its secret store (`apps/server/src/peer/PeerLinks.ts:93-97`, `auth.ts:575`).
- **[S]** It sits behind a Labs flag that is off by default, `linkedEnvironmentsEnabled` (`packages/contracts/src/settings.ts:1564`), and a `peerLinks` capability (`packages/contracts/src/environment.ts:185-188`). The session lasts 30 days and is renewed by use (`EnvironmentAuth.ts:88-91`).
- **[D]** Links are one-way and do not chain (`remote-access.md:78`). Below full access, linked work can change only threads it started and cannot touch projects, settings or further links (`05_remote.md:30-36`).
- **[S]** What A can ask of B: any T3 MCP tool that takes `environmentId` is forwarded as the same call (`apps/server/src/mcp/McpToolAccess.ts:451-456`). That covers `t3_thread_launch` (`apps/server/src/mcp/toolkits/project/tools.ts:135-140`), `delegate_task` with `target.environmentId` (`packages/contracts/src/orchestratorMcp.ts:118-122`), and thread list, read, send, wait and interrupt (`orchestratorMcp.ts:363-625`).
- **[S]** A's clients can read B's threads read-only through A (`packages/contracts/src/peerLink.ts:106-114`).
- **[S]** Repository: B must already have a project with the same repository identity, or the call fails and points to `t3_project_clone` (`apps/server/src/peer/RemoteDelegation.ts:184-228`). A delegated task runs in B's project checkout and worktree isolation is refused; `t3_thread_launch` with a worktree strategy is the alternative (`RemoteDelegation.ts:295-303`).
- **[S]** Thread move (handoff): only the user can accept it (`apps/server/src/peer/handoff/ThreadHandoff.ts:53-56`). It carries up to 2,000 messages and a git bundle of unpushed commits plus a working-tree snapshot, at most 50 MB, into a new worktree on B (`orchestratorMcp.ts:698-726`, `apps/server/src/peer/handoff/HandoffGit.ts:12-13`).
- **[D]** Ignored files such as `.env` stay behind, and submodules block a move (`remote-access.md:95-97`).
- **[S]** There is no cross-machine worktree move: `t3_worktree_handoff` (`packages/contracts/src/worktreeMcp.ts:5`) and `t3_thread_transfer` (fork or merge, `apps/server/src/mcp/toolkits/thread/tools.ts:169-172`) are local.
- **[S]** Providers: B's own instances and sign-ins are used; A picks from B's capabilities (`RemoteDelegation.ts:231-267`).
- **[S]** MCP servers are defined in B's environment settings or project overrides (`settings.ts:1304,1695`, `apps/server/src/mcp/resolveAgentTools.ts:23-37`). "A thread switches servers, it never defines one" (`packages/contracts/src/agentTools.ts:147-156`).
- **[S]** The forwarded launch carries no MCP definitions (`RemoteDelegation.ts:369-388`; a grep for `toolOverrides` in `orchestratorMcp.ts` and `apps/server/src/peer` is empty). `t3.json` defines none either (a grep for `mcp` in `t3ProjectFile.ts` is empty).
- **So a stdio MCP command must exist on B.** Transports are stdio or HTTP (`agentTools.ts:60-104`). `t3_mcp_server_update` accepts `environmentId` for a full-access caller (`apps/server/src/mcp/toolkits/environment/tools.ts:139-147`).
- **[I]** A could therefore register on B an HTTP MCP server whose URL points back at A, if B can reach that URL.

## 5. Offline

- **[D]** The host must stay awake (`remote-access.md:3`).
- **[D]** Cached shell and thread snapshots stay readable offline, and the client retries with backoff (`docs/internals/09_connection-runtime.md:9-12,43-44`; stores at `storage.ts:52-54` **[S]**).
- **[D]** Reconnection never replays mutations (`09_connection-runtime.md:58-59`).
- **[S]** An unreachable link is listed as `unreachable` (`peerLink.ts:26`).
- **[I]** Nothing runs offline.

## 6. Push

- **[S]** The server publishes thread activity to the relay (`apps/server/src/relay/AgentAwarenessRelay.ts:455-563`), which sends through APNs and FCM (`infra/relay/src/agentActivity/ApnsClient.ts:292`, `FcmClient.ts:125`).
- **[D]** It needs T3 Connect on both phone and host plus "Publish agent activity"; direct or Tailscale alone gives no background push (`docs/user/mobile-notifications.md:7-9`).

## 7. Protocol surface another program could reuse

- **`/mcp` for outside programs:** PKCE OAuth with stateless registration (`environmentHttp.ts:678-728`), over https or localhost only (`docs/user/outside-agents.md:11`). These sessions are rejected on every other route (`docs/internals/04_environment-auth.md:51-56`).
  - Tools: `t3_thread_launch{environmentId}`, `t3_thread_send|read|wait`, `t3_project_list`, and `t3_environment_links` (`apps/server/src/mcp/toolkits/orchestrator/tools.ts:342-354`; hidden only while links are off, so offered to outside clients **[I]**).
  - `delegate_task` is thread-only (`outside-agents.md:37`).
  - Contract: `packages/contracts/src/orchestratorMcp.ts`.
- **Paired client session (needs `access:write`):** `GET /.well-known/t3/environment` and `POST /api/auth/pairing-token` (`environmentHttp.ts:587,631`); WS RPCs `peerLinks.list|link|unlink|pairClient|pairLink` and `threadHandoff.options|start|cancel|adopt` (`rpc.ts:638-651`).
- **Host CLI, no OAuth:** `t3 pair`, `t3 auth pairing create`, `t3 auth session issue` (`cli/auth.ts:293`), `t3 environment link|list` (`apps/server/src/cli/environment.ts:208,279`), `t3 thread start|send|list` (`apps/server/src/cli/thread.ts:966-1199`).

## Not found, or docs only

- Code that enforces "links do not chain" (grepped `chain` in `apps/server/src/peer` and `linkOrigin.ts`).
- Which of `apps/mobile` and `apps/mobile-nitro` ships; both exist (`AGENTS.md:59`).
- Clerk code (grepped `clerk` in `infra/relay/src/auth`).
- "Add to another machine" is `apps/web/src/components/AddProjectToMachineDialog.tsx:287` **[I]**: it adds a project on another connected machine.
- "Auto balance" (also labelled "Load balancing") is a per-client choice of host for new threads (`remote-access.md:39-41`).

## Facts most likely to constrain the design

1. There is no shared store and no sync. Each machine owns its SQLite, projects and settings, and only clients aggregate (`config.ts:154`, `05_remote.md:9-11`).
2. An agent's MCP servers and provider sign-ins resolve on the machine that runs it. A stdio bridge to a local socket on A cannot serve an agent on B; only an HTTP MCP URL that B can reach could (`agentTools.ts:147-156`, `RemoteDelegation.ts:369-388`).
3. Linking is a Labs beta that is off by default, one-way, and fenced below full access; changing settings or MCP servers on B needs a full-access link (`settings.ts:1564`, `05_remote.md:30-36`).
4. The repository must already be on B. Delegated tasks run in B's main checkout; only a user-accepted move carries unpushed work, capped at 50 MB and without ignored files (`RemoteDelegation.ts:184-303`, `HandoffGit.ts:12-13`).
5. Background push needs T3 Connect, and the host must be awake. **[D]** Showing a host page on another device is done with streamed browser tabs or the preview tunnel (`remote-access.md:51-58`).
