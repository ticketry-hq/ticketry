# Adversarial check of the wire-protocol report

I checked the T3 Code checkout at `d0773a65` (`git log -1` shows `d0773a6540`). All paths are relative to that checkout. I ran nothing and modified nothing. `node_modules` is absent (`ls node_modules` reports "No such file"), so Effect's own `RpcMessage` source could not be read.

## Spot-check verdicts

I checked 24 claims. 17 hold, 4 are wrong, and 3 are unsupported or only partly supported.

| # | Claim | Verdict | Evidence |
|---|---|---|---|
| 1 | `t3 auth session issue` issues the session locally through `EnvironmentAuth.layerRuntime` and does not call the running server. Revoke and approve go through the server. | HOLDS | `apps/server/src/cli/auth.ts:34-55` (`runWithEnvironmentAuth`), `:57-61` (`changeAccess` via `RunningServer.changeState`), `:293-326` (`sessionIssueCommand` calls `environmentAuth.issueSession`) |
| 2 | Session defaults: method `bearer-access-token`, subject `cli-issued-session`, deviceType `bot`, TTL 30 days. WebSocket ticket TTL 5 minutes. | HOLDS | `apps/server/src/auth/EnvironmentAuth.ts:61`, `:1381-1408`; `apps/server/src/auth/SessionStore.ts:492-493,736,1054` |
| 3 | With no `--scope`, the default is `AuthStandardClientScopes`. Passing `--scope` replaces the whole set. Scope strings such as `orchestration:read`. | HOLDS | `packages/contracts/src/auth.ts:155-172` (the list), `:31-49` (the literals); `apps/server/src/cli/authScopes.ts:4-11` |
| 4 | `--json` output shape. `--token-only` prints the token and a newline. | WRONG (minor) | The JSON is pretty-printed with a 2-space indent (`JSON.stringify(…, null, 2)`), not on one line (`apps/server/src/cliAuthFormat.ts:124-138`). `--token-only` returns `token + "\n"` (`:120-122`), and the CLI prints that with `Console.log`, which adds a second newline (`cli/auth.ts:310-315`). Trim the output. |
| 5 | `Bearer` is matched case-insensitively. Credential order is cookie, Bearer, DPoP, legacy cookie. Only cookie credentials get the Origin check, and a missing Origin is allowed. | HOLDS | `EnvironmentAuth.ts:742-749` (`/^Bearer /i`), `:760-786`, `:798-801`, `:892-901` |
| 6 | Ticket routes are `POST /api/auth/websocket-ticket` and `/api/auth/websocket-ticket/:use`, with use `rpc` or `media`. The response is `{ticket, expiresAt}`. | HOLDS | `packages/contracts/src/environmentHttp.ts:616-628`; `packages/contracts/src/auth.ts:253-268`; `apps/server/src/auth/http.ts:470-497` |
| 7 | On `/ws` the ticket's audience must be `rpc`. | WRONG | The audience is checked only when present: `session.audience !== undefined && session.audience !== use` (`EnvironmentAuth.ts:1593-1597`). `/ws` passes `use = "rpc"` (`apps/server/src/ws.ts:4108`). A ticket from the bare path has no `aud` (`SessionStore.ts:1060`) and is also accepted. |
| 8 | Ticket verification does not consume the ticket, so it can be reused until it expires. | HOLDS for sessions without DPoP | `SessionStore.ts:1086-1153` records nothing. A DPoP-bound ticket has its jti consumed on first use (comment and `verifyRequestDpopProof`, `EnvironmentAuth.ts:1600-1618`). CLI-issued bearer sessions carry no thumbprint (`EnvironmentAuth.ts:1381-1393`), so the recipe is unaffected. |
| 9 | `/ws` requires `?orchestrationProtocol=2`. A missing or wrong value gets HTTP 426 `{code:"orchestration_protocol_incompatible",message,orchestrationProtocolVersion:2}`. | HOLDS | `ws.ts:899-904` (`hasCompatibleOrchestrationProtocol`), `:4089-4104`; `packages/contracts/src/environment.ts:14-17` |
| 10 | Server setup is `RpcServer.make(…, {disableTracing, disableFatalDefects})` with `RpcSerialization.layerJson`, and `frameParts` turns on frame splitting. | HOLDS | `ws.ts:4066-4070,4130,4164,4213`; `packages/shared/src/socketFrameParts.ts:6`. Effect is pinned at `effect: 4.2.0` (`pnpm-workspace.yaml:77`). |
| 11 | Frame shapes: Request `{_tag,id,tag,payload,headers:[]}`, Exit Success/Failure, Chunk `{requestId,values}`, Ack, Interrupt `{requestId,interruptors:[]}`, Pong. | HOLDS for the shapes shown | `packages/client-runtime/src/operations/commands.performance.test.ts:41-45,64-88`; `scripts/scenarios/back-keeps-repository-lookup-dismissed.e2e.ts:23-27`; `packages/client-runtime/src/rpc/session.test.ts:256-262,654`; `apps/server/src/ws.test.ts:1176,1289,1389`; `apps/server/src/socketHeartbeat.ts:7-10` |
| 12 | One text frame may carry a single message or an array. | UNSUPPORTED server→client | The cited scenario shows only frames the client sends (`reopening-browser-keeps-the-newer-thread.e2e.ts:47-58`). Nothing cited shows the server sending arrays. The parser that accepts both stays harmless. |
| 13 | The heartbeat Pong is sent every 20 s. | HOLDS, with a nuance | `socketHeartbeat.ts:7-27`. The first Pong arrives only after 20 s, because `Effect.delay` runs before each write. |
| 14 | Method tags are `orchestration.launchThread` and `orchestration.dispatchCommand`. Both need orchestration:operate. | HOLDS | `packages/contracts/src/orchestrationV2.ts:4298-4322`; `packages/contracts/src/rpc.ts:2291-2295,2427-2431`; `apps/server/src/auth/RpcAuthorization.ts:47,65` |
| 15 | Launch input fields and required/optional flags. `workspaceStrategy` union. `modelSelection` accepts the legacy `provider` key. | HOLDS | `orchestrationV2.ts:4369-4389,858-881`; `packages/contracts/src/modelSelection.ts:9-51` |
| 16 | `runtimeMode` and `interactionMode` literals. Default models: codex `gpt-6-astra`, claudeAgent `claude-opus-5-5`. Default instance id equals the driver kind. | HOLDS | `packages/contracts/src/providerPolicy.ts:25-30,45`; `packages/contracts/src/model.ts:129-130,140,156-158`; `packages/contracts/src/providerInstance.ts:119-120` |
| 17 | A reused `threadId` with a new `commandId` fails with `OrchestratorThreadAlreadyExistsError`. | WRONG on the wire | The orchestrator does raise it internally (`apps/server/src/orchestration-v2/Orchestrator.ts:259-266,4333-4339`). The launch RPC error schema, however, is `OrchestrationV2ThreadLaunchError \| EnvironmentAuthorizationError` (`rpc.ts:2427-2431`). `ws.ts:2451-2459` maps `ThreadLaunchError` to `OrchestrationV2ThreadLaunchError{commandId, projectId, message:"Failed to launch thread", cause, threadIdTaken?:true}`, and sets `threadIdTaken: true` exactly when the inner cause is `OrchestratorThreadAlreadyExistsError`. Schema: `orchestrationV2.ts:4704-4714`. |
| 18 | Receipt replay: a rejected receipt raises an error, a receipt whose threadId differs raises an error, and a hit returns `{sequence, storedEvents, replayed:true}`. | HOLDS internally | `Orchestrator.ts:17566-17612,17618-17643`. On the launch RPC these also reach the client wrapped as `OrchestrationV2ThreadLaunchError` (see #17). |
| 19 | `resumed` semantics, the `<commandId>:initial-message` fallback, and the uninterruptible launch. | HOLDS | `apps/server/src/orchestration-v2/ThreadLaunchService.ts:1667-1700,1793-1807` |
| 20 | A `root` strategy is rewritten only for the scratch project. | HOLDS | `ThreadLaunchService.ts:1563-1578`; `apps/server/src/project/ManagedProjectFolders.ts:370-375` returns `none` unless `isScratchRoot` |
| 21 | `OrchestrationV2DispatchCommandError` `_tag` (the report marked it inferred). | HOLDS, now verified | `orchestrationV2.ts:4676-4684` defines `{commandId, commandType, message, detail?, cause?}`. `ws.ts:2213-2223` passes `EnvironmentAuthorizationError` through unwrapped. |
| 22 | HTTP snapshot routes need `x-t3-orchestration-protocol: 2` and orchestration:read. The thread body is `{snapshotSequence, projection}` sent as `application/json`. A shell flag counts only when its value is `"1"`. | HOLDS | `environmentHttp.ts:106-110,736-746,777-790`; `apps/server/src/orchestration-v2/http.ts:109-123,192,202-224` |
| 23 | `t3 project add` output lines and the order it tries the server then local. | HOLDS | `apps/server/src/cli/project.ts:365-396,488-498,521-523` |
| 24 | The web route `/_chat/$environmentId/$threadId` gives a public path `/<env>/<thread>`. The legacy `/threads/…` redirects there. | HOLDS | `apps/web/src/routes/_chat.$environmentId.$threadId.tsx:4`; `apps/web/src/routes/threads.$environmentId.$threadId.tsx:4-7` |
| 25 | A successful pairing on `/pair` calls `location.replace("/")`. | WRONG (mechanism) | It calls `router.history.replace("/")`, then `router.history.flush()`, then `window.location.reload()` (`apps/web/src/routes/pair.tsx:48-50`). The `/` destination holds. The plan's citation `pair.tsx:23` is the redirect for an already-authenticated visit, not the success path. |
| 26 | Project fields list. | WRONG (incomplete) | `packages/contracts/src/project.ts:180-199` also has `repositoryIdentity?`, `faviconPath?`, `projectIcon?`, `defaultThreadEnvMode?` and `autoPull?`. `ProjectCreatePayload` cannot set `defaultThreadEnvMode`; only `project.update` can (`project.ts:208-238`). |
| 27 | The descriptor route needs no auth (the report marked it inferred). | HOLDS as far as the contract shows | The endpoint has no `.middleware` (`environmentHttp.ts:586-590`). The top-level `EnvironmentHttpApi` composition is plain `.add(...)` with no middleware (`environmentHttp.ts:1112-1121`). Any server-level HTTP middleware outside the contract was not traced. |
| 28 | The scope needed for the upgrade or the ticket mint (an open question in the report). | RESOLVED | Neither checks a scope. `layerAuthenticatedAuth` only authenticates (`apps/server/src/auth/http.ts:253-283`). The ticket handlers call no `requireEnvironmentScope` (`auth/http.ts:470-497`). The `/ws` upgrade only authenticates (`ws.ts:4108`). Scopes are enforced per method by `RpcAuthorization.layer(session.scopes, …)` (`ws.ts:4134`). |
| 29 | The project-mutation RPC tag (the report said it was not traced). | RESOLVED | `projects.mutate` (`rpc.ts:523,1786`), scope orchestration:operate (`RpcAuthorization.ts`, `WS_METHODS.projectsMutate`). On HTTP, the scopes come from `requiredScopesForProjectMutation`. That is operate only, plus settings scopes when `scripts` is sent (`packages/contracts/src/settings.ts:2166-2178`). |

---

# Corrected report

# T3 control surface: the recipe for a headless client

Source: T3 Code at commit `d0773a65`, the commit release t3@0.1.14 was built from. Every path below is relative to that checkout. Nothing was run. Claims marked **inferred** are reasoned from the code and still need a Phase 0 runtime check. Items marked **not found** could not be settled from the repo.

---

## 1. Auth

### 1.1 `t3 auth session issue`: a bearer token for the script

- **Definition:** `apps/server/src/cli/auth.ts:293-326`.
- **Flags:**
  - `--base-dir`, which is the same as setting `T3CODE_HOME` (`cli/config.ts:47-52`), and `--dev-url`. Both come from `authLocationFlags` (`cli/config.ts:221-224`).
  - `--scope`, repeatable.
  - `--ttl`, which accepts forms like `5m`, `1h`, `30d` or `15 minutes` (`cli/auth.ts:63-67`).
  - `--label`, `--subject`, `--token-only` and `--json`.
- **Issued locally.** The command does not call the running server. `runWithEnvironmentAuth` builds `EnvironmentAuth.layerRuntime` from the server config and writes the session itself (`cli/auth.ts:34-55`). Only revoke and approve go through the running server (`cli/auth.ts:57-61`).
- **Session properties:**
  - Method `"bearer-access-token"`.
  - Default subject `"cli-issued-session"` (`apps/server/src/auth/EnvironmentAuth.ts:61`, `:1381-1408`).
  - Client deviceType `"bot"`.
  - Default TTL 30 days (`apps/server/src/auth/SessionStore.ts:492,736`).
  - No proof-key thumbprint, so the session is not DPoP-bound (`EnvironmentAuth.ts:1381-1393`).
- **Scopes:**
  - With no `--scope`, the session gets `AuthStandardClientScopes` (`packages/contracts/src/auth.ts:155-172`): orchestration:read, orchestration:operate, settings:write, providers:manage, environment:maintain, preview:operate, diagnostics:read, terminal:read, terminal:operate, source-control:write, filesystem:read, filesystem:write, relay:read, access:read, access:write, relay:write.
  - Passing `--scope` replaces that whole set (`apps/server/src/cli/authScopes.ts:4-11`). The grantable literals are listed at `packages/contracts/src/auth.ts:31-50,75-77`.
  - Least privilege for this recipe: `--scope orchestration:read --scope orchestration:operate`.
    - `orchestration.dispatchCommand` and `orchestration.launchThread` need orchestration:operate (`apps/server/src/auth/RpcAuthorization.ts:47,65`).
    - Thread and shell snapshots need orchestration:read (`apps/server/src/orchestration-v2/http.ts:192,205`).
    - Project mutations need orchestration:operate, plus settings scopes only when `scripts` is sent (`packages/contracts/src/settings.ts:2166-2178`).
    - **[corrected]** The `/ws` upgrade and the ticket mint check no scope, only that the session is valid. `layerAuthenticatedAuth` only authenticates (`apps/server/src/auth/http.ts:253-283`). The ticket handlers do not call `requireEnvironmentScope` (`auth/http.ts:470-497`). The upgrade calls `authenticateWebSocketUpgrade` (`ws.ts:4108`). Scopes are enforced per method by `RpcAuthorization.layer(session.scopes, …)` (`ws.ts:4134`). The two scopes above are therefore enough for this recipe.
- **Output** (`apps/server/src/cliAuthFormat.ts`):
  - `--token-only` prints the token followed by a newline (`:120-122`). **[corrected]** The CLI prints that string with `Console.log` (`cli/auth.ts:310-315`), which adds a second newline. Trim the output.
  - `--json` prints the following object. **[corrected]** It is pretty-printed with a 2-space indent, not on one line (`:124-138`).
    ```json
    {"sessionId":"…","token":"…","method":"bearer-access-token","scopes":["orchestration:read","orchestration:operate"],"subject":"cli-issued-session","client":{…},"expiresAt":"…"}
    ```
  - Plain text prints the lines `Issued bearer access token …`, `Scopes:`, `Token:`, `Subject:`, `Client:` and `Expires at:` (`:140-149`).

Example:
```
t3 auth session issue --scope orchestration:read --scope orchestration:operate --ttl 1h --label ticketry-probe --token-only
```

### 1.2 Presenting the bearer token over HTTP

- Send the header `Authorization: Bearer <token>`. The `Bearer` prefix is matched case-insensitively (`apps/server/src/auth/EnvironmentAuth.ts:742-749`).
- Credential order is a cookie first, then Bearer, then DPoP, then the legacy cookie (`EnvironmentAuth.ts:760-786`).
- The cross-origin check rejects only cookie credentials. A request without an `Origin` header is allowed (`EnvironmentAuth.ts:798-819,892-901`). A Node script that sends a Bearer header and no Origin passes.

### 1.3 Presenting the token on the WebSocket

`authenticateWebSocketUpgrade` is at `EnvironmentAuth.ts:1584-1636`. The upgrade query schema is `{wsTicket?, dpop?}` (`:692-695`).

1. **Ticket (recommended).** Mint a ticket over authenticated HTTP:
   ```
   POST /api/auth/websocket-ticket/rpc
   Authorization: Bearer <token>
   ```
   - Route: `packages/contracts/src/environmentHttp.ts:623-628`. The use segment is `"rpc"` or `"media"` (`packages/contracts/src/auth.ts:265-268`).
   - Handler: `apps/server/src/auth/http.ts:484-497`. The rationale is at `auth/http.ts:163-167`: a browser WebSocket cannot set headers.
   - A bare `POST /api/auth/websocket-ticket` (`environmentHttp.ts:616-621`) returns a ticket with no audience, valid for both uses (`auth.ts:259-264`; `SessionStore.ts:1060`).
   - Response: `{"ticket":"<payload>.<sig>","expiresAt":"<ISO>"}` (`auth.ts:253-256`). Default lifetime is 5 minutes (`SessionStore.ts:493,1054`).
   - Pass it as `?wsTicket=<ticket>`. **[corrected]** On a `/ws` upgrade, a ticket that carries an audience must carry `rpc`. A ticket with no audience is also accepted (`EnvironmentAuth.ts:1593-1597`; `/ws` passes `use = "rpc"` at `ws.ts:4108`).
   - **Reuse:** verification is stateless for sessions that are not DPoP-bound. `verifyWebSocketToken` checks the signature and expiry, then looks up the session and rejects it only if the session is unknown, expired or revoked. It does not consume or record the ticket (`SessionStore.ts:1086-1153`). A ticket can therefore be reused for reconnects until it expires.
     - **[corrected]** This does not hold for DPoP-bound sessions: their ticket's jti is consumed on first use (`EnvironmentAuth.ts:1600-1618`). CLI-issued bearer sessions are not DPoP-bound.
     - Minting a fresh ticket per connect is simpler and also valid.
2. **Fallback.** Without `wsTicket`, the upgrade goes through `authenticateRequest`. A cookie or an `Authorization: Bearer` header on the upgrade request is accepted (`EnvironmentAuth.ts:1630-1631`).
   - **Not found:** whether Node 22's built-in `WebSocket` lets a script set an `Authorization` header. Nothing in the repo covers it. Use the ticket.

### 1.4 `t3 auth pairing create` to a browser session

- **Definition:** `apps/server/src/cli/auth.ts:103-134`.
- **Flags:** `--base-dir`, `--dev-url`, repeatable `--scope`, `--ttl`, `--label`, `--base-url` and `--json`.
- **Defaults** (`EnvironmentAuth.ts:1221-1245`):
  - Subject `"one-time-token"`, scopes `AuthStandardClientScopes`.
  - Credential TTL 5 minutes (`apps/server/src/auth/PairingGrantStore.ts:326,474-475`).
  - When managed policy disallows remote clients, creation is refused unless the purpose is `"startup"` (`EnvironmentAuth.ts:1247-1258`).
- **Output** (`cliAuthFormat.ts`):
  - `--json`: `{"id","credential","label?","scopes","expiresAt","pairUrl?"}` (`:50-62`).
  - Text: `Issued client pairing token <id>.`, `Token: …`, `Pair URL: …`, `Expires at: …` (`:65-72`).
  - `pairUrl = new URL("/pair", baseUrl)` with hash `#token=<credential>` (`:40-48`). It appears only when a base URL is known.
- **Exchange route:** `POST /api/auth/browser-session` with body `{"credential":"<credential>"}` (`environmentHttp.ts:601-606`; `auth.ts:196-198`).
  - Reply: `{"authenticated":true,"scopes":[…],"permissions"?:…,"sessionMethod":"browser-session-cookie","expiresAt":"…"}` (`auth.ts:201-206`).
  - Handler: `auth/http.ts:327-365`. It consumes the one-time credential (`EnvironmentAuth.ts:1015-1017`) and issues a `browser-session-cookie` session with the default 30-day TTL (`EnvironmentAuth.ts:1021-1032`).
- **Cookie attributes:** `HttpOnly`, `Path=/`, `SameSite=Lax`, and `Secure` only over https (`auth/http.ts:216-221`). It expires with the session (`auth/http.ts:346-351`).
- **Cookie name** (`apps/server/src/auth/utils.ts:15-44`):
  - Desktop mode: `t3_session_<port>`.
  - Remote-reachable host, not in development: `t3_session_<first 12 hex of sha256(environmentId)>`.
  - Otherwise, including loopback: `t3_session_<port>_<first 12 hex of sha256(instanceKey)>`.
  - The legacy name `t3_session` is used only in web mode on a remote-reachable host outside development (`utils.ts:46-54`).
- **How the web client uses the token:**
  - `getPairingTokenFromUrl` reads `#token=` first, then `?token=` (`packages/shared/src/remote.ts:148-156`).
  - The root route's `beforeLoad` calls `resolveInitialServerAuthGateState` (`apps/web/src/routes/__root.tsx:97`).
  - On any path other than `/pair`, a URL token is exchanged and the user stays on that path (`apps/web/src/environments/primary/auth.ts:360-407`; `bootstrapServerAuth` at `:316-340`).
  - On `/pair`, a token is treated as explicit pairing (`auth.ts:362-370`). **[corrected]** Success calls `router.history.replace("/")`, then `router.history.flush()`, then `window.location.reload()` (`apps/web/src/routes/pair.tsx:48-50`). An already-authenticated visit to `/pair` redirects to `/` (`pair.tsx:18-24`, with the `throw redirect` at `:23`).
  - **Inferred, needs a Phase 0 check:** `http://<host>:<port>/<environmentId>/<threadId>#token=<credential>` authenticates and lands on the thread directly. Only `/pair` sends the user to `/`.
- `GET /api/auth/session` returns the current session state (`environmentHttp.ts:594-598`).

---

## 2. WebSocket RPC

### 2.1 Endpoint
```
ws://<host>:<port>/ws?orchestrationProtocol=2&wsTicket=<ticket>
```
- **Path:** `GET /ws` (`apps/server/src/ws.ts:4089-4092`).
- **Protocol version.** Version 2 goes in the query parameter `orchestrationProtocol=2` and is required.
  - The constant `ORCHESTRATION_PROTOCOL_QUERY_PARAM = "orchestrationProtocol"` is at `packages/contracts/src/environment.ts:16`.
  - If the parameter is missing or wrong, the server answers HTTP 426 with `{"code":"orchestration_protocol_incompatible","message":…,"orchestrationProtocolVersion":2}` (`ws.ts:4095-4104,899-904`).
  - The header form `x-t3-orchestration-protocol` (`environment.ts:17`) is what the HTTP snapshot routes use (§5).
- **Optional query parameters:**
  - `clientCapabilities` (`environment.ts:20-24`; `ws.ts:906-912`).
  - Analytics parameters such as `clientSurface`, `clientAppVersion`, `clientDeviceType` and `clientOs` (`ws.ts:928-937`).
  - **Do not set `frameParts`.** It turns on splitting of large frames (`ws.ts:4213-4222`; `packages/shared/src/socketFrameParts.ts:6`).
- **Server setup:** `RpcServer.make(ServerWsRpcGroup, {disableTracing:true, disableFatalDefects:true})` with `RpcSerialization.layerJson` (`ws.ts:4066-4070,4128-4164`). Effect 4.2.0 is pinned at `pnpm-workspace.yaml:77`. Every frame is a JSON text message.

### 2.2 Framing

These are literal shapes from T3's own tests and scenarios. Effect's `RpcMessage` source is **not available**, because `node_modules` is absent.

| Direction | Frame | Evidence |
|---|---|---|
| client→server | `{"_tag":"Request","id":"1","tag":"<method>","payload":{…},"headers":[]}`. `traceId` (32 hex), `spanId` (16 hex) and `sampled` are optional. | `packages/client-runtime/src/operations/commands.performance.test.ts:41-45,64-78`; sent without trace fields in `packages/effect-acp/src/protocol.ts:1123-1129` |
| server→client | Success: `{"_tag":"Exit","requestId":"1","exit":{"_tag":"Success","value":…}}` | `scripts/scenarios/back-keeps-repository-lookup-dismissed.e2e.ts:23-27`; `commands.performance.test.ts:84-88` |
| server→client | Failure: `{"_tag":"Exit","requestId":"1","exit":{"_tag":"Failure","cause":[{"_tag":"Fail","error":{"_tag":"<ErrorTag>",…}}]}}`. An interrupt cause looks like `{"_tag":"Interrupt","fiberId":null}`. | `scripts/scenarios/closing-editor-retries-latest-autosave.e2e.ts:50-68`; `packages/client-runtime/src/rpc/session.test.ts:654` |
| server→client | Stream chunk: `{"_tag":"Chunk","requestId":"1","values":[…]}` | `session.test.ts:256-262` |
| client→server | Ack for a stream chunk: `{"_tag":"Ack","requestId":"1"}` | `apps/server/src/ws.test.ts:1176,1389` |
| client→server | Cancel: `{"_tag":"Interrupt","requestId":"1","interruptors":[]}` | `ws.test.ts:1289` |
| server→client | Heartbeat: `{"_tag":"Pong"}`, every 20 s. The first one arrives after 20 s. | `apps/server/src/socketHeartbeat.ts:7-10,13-27` |
| server→client | Socket-level defect: `{"_tag":"Defect","defect":…}` | `session.test.ts:742-745`; comment at `ws.ts:4066` |

**[unverified]** No literal `Die` cause shape was found in the tests (a grep for `_tag: "Die"` returned nothing). The decoder should tolerate cause kinds other than `Fail` and `Interrupt`.

**Ack.**
- Streaming RPCs (`subscribe*`) wait for an Ack before sending more. In `ws.test.ts:1379-1391`, the test takes the first chunk of `subscribeAuthAccess`, writes `{_tag:"Ack",requestId}`, and only then receives more. (That test writes decoded messages through `server.write`, not raw JSON.)
- Windowed terminal output streams are the exception: the server acknowledges those itself and filters client Acks (`apps/server/src/terminal/OutputProtocol.ts:90-141`).
- Rule: send an Ack after every Chunk. On the exempt streams the extra Ack is harmlessly filtered.
- This recipe's calls, `launchThread` and `dispatchCommand`, are unary. They return a single Exit and need no Ack.

**Ping.**
- No client `{"_tag":"Ping"}` literal was found. The heartbeat comment refers to client pings (`socketHeartbeat.ts:5-6`), and the T3 client gives up after 15 s with no frame (`packages/client-runtime/src/rpc/protocol.ts:11-13`).
- The server's 20 s Pong keeps the connection alive, so the script does not need to send pings. Unsolicited Pongs should be ignored (`socketHeartbeat.ts:9`).

**Request ids.**
- Use decimal strings (`"1"`, `"2"`, …). Tests use string ids: `RpcMessage.RequestId("config")` at `ws.test.ts:1175` and `"1"`/`"2"` at `OutputProtocol.test.ts:71,225-227`. One test uses a numeric id (`commands.performance.test.ts:71`).
- **Not found:** the authoritative wire type, which lives in Effect's own encoder. Key the pending-request map by `String(requestId)`.

**Batching.** **[unverified]** That the server sends arrays is not shown. The cited evidence shows only the web client sending a JSON array of messages in one frame (`scripts/scenarios/reopening-browser-keeps-the-newer-thread.e2e.ts:47-58`). A parser that accepts both a single object and an array is safe either way.

### 2.3 Example request and replies
```json
{"_tag":"Request","id":"1","tag":"orchestration.dispatchCommand","payload":{"type":"thread.archive","commandId":"6f1c…","threadId":"b2e4…"},"headers":[]}
```
```json
{"_tag":"Pong"}
{"_tag":"Exit","requestId":"1","exit":{"_tag":"Success","value":{"sequence":431}}}
```
Failure reply for the same request:
```json
{"_tag":"Exit","requestId":"1","exit":{"_tag":"Failure","cause":[{"_tag":"Fail","error":{"_tag":"OrchestrationV2DispatchCommandError","commandId":"6f1c…","commandType":"thread.archive","message":"…"}}]}}
```
- The dispatch reply `{sequence}` is at `ws.ts:2212`. The error mapping is at `ws.ts:2213-2223`.
- **[corrected]** The error's `_tag` is verified, not inferred. `OrchestrationV2DispatchCommandError` has the fields `{commandId, commandType, message, detail?, cause?}` (`packages/contracts/src/orchestrationV2.ts:4676-4684`).
- The RPC's error union is `OrchestrationV2DispatchCommandError | EnvironmentAuthorizationError` (`rpc.ts:2291-2295`). A scope failure passes through unwrapped as `EnvironmentAuthorizationError` (`ws.ts:2214`).

---

## 3. `orchestration.launchThread`

- **Tag:** `orchestration.launchThread` (`packages/contracts/src/orchestrationV2.ts:4317`; RPC at `packages/contracts/src/rpc.ts:2427-2431`).
- **Error union:** `OrchestrationV2ThreadLaunchError | EnvironmentAuthorizationError` (`rpc.ts:2430`).
- **Scope:** orchestration:operate (`RpcAuthorization.ts:65`).

### 3.1 Input `OrchestrationV2ThreadLaunchInput` (`orchestrationV2.ts:4369-4389`)

| field | req | type |
|---|---|---|
| `commandId` | yes | CommandId: a trimmed, non-empty branded string. Any string works; use a UUID (`packages/contracts/src/baseSchemas.ts:313-332`). |
| `projectId` | yes | ProjectId (§6) |
| `title` | yes | TrimmedNonEmptyString |
| `modelSelection` | yes | `{instanceId, model, options?}`. The legacy key `provider` is accepted in place of `instanceId` (`packages/contracts/src/modelSelection.ts:9-51`). |
| `runtimeMode` | yes | `"approval-required" \| "auto-accept-edits" \| "auto" \| "full-access"` (`packages/contracts/src/providerPolicy.ts:25-30`) |
| `interactionMode` | yes | `"default" \| "plan"` (`providerPolicy.ts:45`) |
| `workspaceStrategy` | yes | `{type:"root", branch?}` \| `{type:"existing_worktree", worktreePath, branch?}` \| `{type:"worktree", baseRef, branch?, startFromOrigin?, repositories?:[{path}]}` (`orchestrationV2.ts:858-881`) |
| `creationSource` | no | `"web" \| "mobile" \| "mcp" \| "provider" \| "server"` (`orchestrationV2.ts:104-110`). The WebSocket handler defaults it to `"web"`. |
| `threadId` | no | ThreadId. Supply it for idempotent launches (§3.4). |
| `reuseExistingThread` | no | boolean. It requires `threadId` (`ThreadLaunchService.ts:1514-1519`). |
| `generateTitle` | no | boolean |
| `initialMessage` | no | `{messageId?, text, context?, attachments:[]}`. `attachments` is required. |

- **Provider ids.** The default instance id equals the driver kind (`packages/contracts/src/providerInstance.ts:119-120`). The driver kinds are `"codex"` and `"claudeAgent"` (`packages/contracts/src/model.ts:129-130`).
- **Default models:** codex `"gpt-6-astra"`, claudeAgent `"claude-opus-5-5"` (`model.ts:140,156-158`).
- **The instance must be enabled,** or the launch fails (`ThreadLaunchService.ts:1522-1526`). The examples below assume the default instance ids. I did not trace an RPC that lists provider instances.

### 3.2 Minimal Claude launch
**[corrected]** I added `initialMessage.messageId`, because plan step 0A-4 requires a message id chosen in advance. The field is optional in the schema (`orchestrationV2.ts:4382`).
```json
{"_tag":"Request","id":"1","tag":"orchestration.launchThread","headers":[],"payload":{
  "commandId":"0b6a2c55-6f0e-4c1e-9d43-2a9b1c7e5f10",
  "threadId":"5d8e9f20-1a2b-4c3d-8e4f-5a6b7c8d9e0f",
  "projectId":"<projectId>",
  "title":"CODING-1234 probe",
  "modelSelection":{"instanceId":"claudeAgent","model":"claude-opus-5-5"},
  "runtimeMode":"approval-required",
  "interactionMode":"default",
  "workspaceStrategy":{"type":"root"},
  "creationSource":"server",
  "initialMessage":{"messageId":"<uuid>","text":"Say hello and stop.","attachments":[]}
}}
```

### 3.3 Minimal Codex launch
```json
{"_tag":"Request","id":"2","tag":"orchestration.launchThread","headers":[],"payload":{
  "commandId":"9c1d…","threadId":"e7a0…","projectId":"<projectId>","title":"CODING-1234 codex probe",
  "modelSelection":{"instanceId":"codex","model":"gpt-6-astra"},
  "runtimeMode":"approval-required","interactionMode":"default",
  "workspaceStrategy":{"type":"existing_worktree","worktreePath":"/abs/path/to/worktree"},
  "initialMessage":{"messageId":"<uuid>","text":"Say hello and stop.","attachments":[]}
}}
```

### 3.4 Reply and server behavior

**Success value:** `OrchestrationV2ThreadLaunchResult` = `{"threadId":"…","projection":{…§5.3…},"resumed":false,"sequence":123}` (`orchestrationV2.ts:4392-4398`). Older servers omit `sequence`.

The WebSocket handler (`ws.ts:2367-2460`) does the following:
- Stamps `createdBy:"user"` and `creationSource: input.creationSource ?? "web"`.
- Rewrites the strategy with `resolveClientWorkspaceStrategy`. A `worktree` request on a non-git project with no task plan becomes `root` (`ThreadLaunchService.ts:1912-1921`).
- Runs `checkWorktreeBase`.
- Maps the reply's projection through `projectThreadProjectionForWire`.
- **[corrected]** Maps every `ThreadLaunchError` to `OrchestrationV2ThreadLaunchError{commandId, projectId, message:"Failed to launch thread", cause, threadIdTaken?:true}` (`ws.ts:2443-2459`; schema at `orchestrationV2.ts:4704-4714`).

The launch flow (`apps/server/src/orchestration-v2/ThreadLaunchService.ts:1500-1808`):
- It dispatches `thread.create` under `commandId`, with the initial message folded in (`:1607-1643`).
- If that created no run, it dispatches the message separately under commandId `<commandId>:initial-message` (`:1667-1697`).
- A `root` strategy is rewritten only for the scratch project (`:1563-1578`; `apps/server/src/project/ManagedProjectFolders.ts:370-375`).
- The flow is `Effect.uninterruptible`, so a dropped socket does not abort a launch already underway (`:1805-1807`).

**Deduplication:**
- Workspace preparation is reserved per commandId (`ThreadLaunchService.ts:1426-1437,1716`). The flow reads the receipt for `commandId` (`:1521,436-439`). With no `threadId`, it recovers the threadId from an accepted `thread.create` receipt (`:1528-1557`).
- In the Orchestrator (`apps/server/src/orchestration-v2/Orchestrator.ts`), `dispatchCommandWithReceipt` looks up `commandReceipts.getByCommandId` and replays a hit (`:17618-17643`). `replayCommandReceipt` (`:17566-17612`) then:
  - raises `OrchestratorCommandPreviouslyRejectedError` if the earlier command was rejected;
  - raises `OrchestratorCommandIdConflictError` if the receipt's threadId differs from the request's;
  - otherwise returns `{sequence: receipt.resultSequence, storedEvents, replayed:true}`.
  - A committed receipt found on the second write path also yields `replayed:true` (`:17843-17907`).
  - **[corrected]** On the launch RPC, the client sees neither of these class names. Both arrive wrapped as `OrchestrationV2ThreadLaunchError` with `message:"Failed to launch thread"` (`ws.ts:2451-2459`).
- `resumed` is `true` when the initial message was already accepted or the claim was replayed (`ThreadLaunchService.ts:1796-1800`).
- **Rule for Ticketry:** a retry must reuse the same `commandId` and the same `threadId`. Tombstoned thread ids stay reserved (`Orchestrator.ts:4332`).
  - **[corrected]** A retry that keeps the `threadId` but uses a new `commandId` fails on the wire as `OrchestrationV2ThreadLaunchError` with `threadIdTaken: true` (`ws.ts:2457-2459`; `orchestrationV2.ts:4711-4712`).
  - Internally that error is `OrchestratorThreadAlreadyExistsError` ("Thread X already exists. Use a new thread id.", `Orchestrator.ts:259-266,4333-4339`).
  - Match on `threadIdTaken`, not on the orchestrator class name.

---

## 4. `orchestration.dispatchCommand`

- **Tag:** `orchestration.dispatchCommand` (`rpc.ts:2291-2295`).
- **Input:** an `OrchestrationV2Command`. **Output:** `{sequence}` (`orchestrationV2.ts:4978-4981,4401-4403`).
- **Scope:** orchestration:operate (`RpcAuthorization.ts:47`).
- Every command carries its own `commandId`. The receipt rules in §3.4 make a retry with the same `commandId` replay instead of running twice.
- Each block below is the request's `payload`.

**`thread.stop`** (`orchestrationV2.ts:3442-3452`). Optional fields: `reason`, `stopDelegatedTasks`.
```json
{"type":"thread.stop","commandId":"c1…","threadId":"<threadId>","reason":"ticketry stop"}
```

**`run.interrupt`** (`orchestrationV2.ts:3842-3849`). Optional fields: `reason`, `holdQueue`. The `runId` comes from `thread.activeRunId` in the shell snapshot or from `projection.runs[]` (§5).
```json
{"type":"run.interrupt","commandId":"c2…","threadId":"<threadId>","runId":"<runId>"}
```

**`thread.archive`** (`orchestrationV2.ts:3501-3505`)
```json
{"type":"thread.archive","commandId":"c3…","threadId":"<threadId>"}
```

**`message.dispatch`** (`orchestrationV2.ts:3754-3802`)
- Required fields: `commandId`, `threadId`, `messageId`, `text`, `attachments`, `dispatchMode`, and the creation fields `createdBy` and `creationSource` (`:116-119`). `createdBy` is one of `"user" | "agent" | "system"` (`:101`).
- The schema demands both creation fields when it decodes the payload. The WebSocket handler then overwrites `createdBy` with `"user"` and keeps the client's `creationSource` (`ws.ts:2195-2200`; `apps/server/src/orchestration-v2/ThreadManagementService.ts:90-114`).
- `dispatchMode` is one of:
  - `{"type":"queue_after_active"}`
  - `{"type":"start_immediately"}`
  - `{"type":"steer_active","targetRunId":"…"}`
  - `{"type":"restart_active","targetRunId":"…"}`
  - `{"type":"defer_start","workspaceStrategy"?:…}`
- Also optional: `modelSelection`, `deliveryIntent` (`"auto"|"steer"|"restart"`), `context`, `titleSeed`, and others.
```json
{"type":"message.dispatch","commandId":"c4…","threadId":"<threadId>","messageId":"m1…",
 "text":"Continue with step 2.","attachments":[],"createdBy":"user","creationSource":"web",
 "dispatchMode":{"type":"queue_after_active"}}
```

**`runtime-request.respond`**, for approvals (`orchestrationV2.ts:3892-3901`).
- `decision` is one of `"accept"|"acceptForSession"|"acceptAlways"|"decline"|"cancel"` (`providerPolicy.ts:58-64`).
- **[corrected]** `decision` is optional. `feedback`, `answers` and `attachmentsByQuestionId` are optional too (`orchestrationV2.ts:3897-3900`).
```json
{"type":"runtime-request.respond","commandId":"c5…","threadId":"<threadId>","requestId":"<runtimeRequestId>","decision":"accept"}
```

Other RPC tags in the same group: `orchestration.forceStopThread`, `orchestration.subscribeThread`, `orchestration.subscribeShell`, `orchestration.getThreadProjection` and `orchestration.stopWorkflow` (`orchestrationV2.ts:4298-4322`).

---

## 5. HTTP snapshots

### 5.1 Request headers
The schema is `OrchestrationProtocolHeaders` (`environmentHttp.ts:106-110`):
```
Authorization: Bearer <token>
x-t3-orchestration-protocol: 2
```
The protocol header is required. A `dpop` header is optional.

### 5.2 Routes

| Route | Body | Evidence |
|---|---|---|
| `GET /api/orchestration/threads/:threadId` | `{snapshotSequence, projection}` | `environmentHttp.ts:785-790`; handler `orchestration-v2/http.ts:202-224` |
| `GET /api/orchestration/shell?omitIdleSubagents=1&omitOlderSettled=1&resumeFrom=<n>` | shell snapshot (§5.4) or `{"resumable":true}`. A flag counts only when its value is `"1"`. | `environmentHttp.ts:738-746,777-782`; handler `orchestration-v2/http.ts:109-123` |
| `GET /api/orchestration/threads/:threadId/transcript`, `…/bounded`, `…/history` | not detailed here | `environmentHttp.ts:793-816` |

**Thread snapshot body encoding.** The body is one JSON document, sent chunked, with `Content-Type: application/json` (`orchestration-v2/http.ts:223`). It is byte for byte `JSON.stringify` of the toCodecJson encoding, produced chunk by chunk as the body is read (`apps/server/src/orchestration-v2/threadSnapshotBody.ts:215-218`). It is not NDJSON. Read the whole body, then parse it once.

**Errors:**
- 401: `{"_tag":"EnvironmentAuthInvalidError","code":"auth_invalid","reason":…,"traceId":…}` (`environmentHttp.ts:180-197`).
- 403: `insufficient_scope` (`environmentHttp.ts:199-215`).
- 404 for an unknown thread: `{"code":"not_found","reason":"thread_not_found"}` (`orchestration-v2/http.ts:139-141`; `environmentHttp.ts:279-289`).

### 5.3 Thread snapshot

The full schema `OrchestrationV2ThreadDetailSnapshot` also allows `historyCursor?`, `hasMoreHistory?` and `latestLocalTurnOrdinal?` (`orchestrationV2.ts:4552-4559`). This endpoint sends only `snapshotSequence` and `projection`.

```json
{
  "snapshotSequence": 431,
  "projection": {
    "thread": {"id":"…","projectId":"…","title":"…","providerInstanceId":"claudeAgent","modelSelection":{…},
               "runtimeMode":"approval-required","interactionMode":"default","branch":null,"worktreePath":null,
               "archivedAt":null,"createdAt":"…","updatedAt":"…", "…":"…"},
    "runs": [{"id":"…","threadId":"…","ordinal":1,"providerInstanceId":"claudeAgent","modelSelection":{…},
              "providerThreadId":"…","userMessageId":"…","status":"running",
              "requestedAt":"…","startedAt":"…","completedAt":null,"workspacePreparation":{…}}],
    "runtimeRequests": [{"id":"…","nodeId":"…","providerTurnId":"…","nativeRequestRef":"…","kind":"permission",
                         "status":"pending","responseCapability":{…},"createdAt":"…","resolvedAt":null}],
    "attempts":[],"nodes":[],"subagents":[],"providerSessions":[],"providerThreads":[],"providerTurns":[],
    "messages":[],"plans":[],"turnItems":[],"checkpointScopes":[],"checkpoints":[],
    "contextHandoffs":[],"contextTransfers":[],"visibleTurnItems":[],"updatedAt":"…"
  }
}
```

- The projection's field list is at `orchestrationV2.ts:2466-2491`.
- **`projection.thread` (AppThread, `:564-640`) has no status field.** Derive the status from `runs[]`, or read `status` from the shell snapshot.
- Run fields are at `:895-941`. Run `status` is one of `preparing | queued | starting | running | waiting | completed | interrupted | failed | cancelled | rolled_back` (`:792-803`).
- RuntimeRequest fields are at `:1496-1520`:
  - `kind` is one of `command | file-read | file-change | mcp-elicitation | permission | dynamic_tool_call | user_input | auth_refresh` (`providerPolicy.ts:49-55`).
  - `status` is one of `pending | resolved | expired | cancelled`.
  - Optional fields: `decision`, `feedback`, `answers`.

### 5.4 Shell snapshot

```json
{"schemaVersion":…,"snapshotSequence":431,"threads":[ThreadShell…],"archivedThreads":[…],"projects":[…],
 "olderSettled":…,"projectIdentities":…}
```
- Fields: `orchestrationV2.ts:2686-2706`. The resumable answer is `{"resumable":true}` (`:2712-2714`).
- `ThreadShell` (`:2529-2600+`) carries the summary fields Ticketry needs:
  - `status`, which is `"idle"` or a run status (`:2502-2505`).
  - `activeRunId`, `latestRunId`, `activityRunStatus`, `latestRunStopRequested`, `lastError`, `archivedAt`.
  - `pendingRuntimeRequest`: `{id, kind, createdAt, blocking?, userOnly?}` (`:2507-2516`).

---

## 6. Project registration

### 6.1 `t3 project add`

- **Definition:** `apps/server/src/cli/project.ts:409-529`.
- **Arguments:** positional `path`; `--title` (optional); repeatable `--track <folder>`; `--base-dir` (`projectLocationFlags`, `cli/config.ts:226-228`).
- **No `--json` flag.**
- **Route.** The command goes through the running server when one is live: it fetches `GET /api/projects`, then `POST /api/projects/mutate` with `AuthStandardClientScopes` (`project.ts:365-375`).
  - If no server is running, it writes locally while holding the server ownership lock (`project.ts:376-394`; `apps/server/src/cli/runningServer.ts:91-128`).
  - If it connected and got no reply, it fails with `RunningServerNoReplyError` instead of writing again (`runningServer.ts:124-127`).
- **Behavior:**
  - The path is normalized (`project.ts:442`), and folders under it are discovered locally (`:502-503`).
  - The CLI generates both `projectId` and `commandId` as UUIDv4 (`:211-212,512-515`).
- **Output**, printed as one plain-text line (`project.ts:396`):
  - New project: `Added project <projectId> (<title>) at <workspaceRoot>.` (`:521`). It may be followed by ` It also covers N other folder(s).` (`:523`).
  - Archived project re-added: `Unarchived project <projectId> (<title>) at <workspaceRoot>.`, possibly followed by ` It now also covers N more folder(s).` (`:488-491`).
  - Existing live project: the command fails with `ProjectAlreadyExistsError {operation:"addProject", projectId, workspaceRoot}` (`:493-498`).
- Parse the id with `/^(?:Added|Unarchived) project (\S+) \(/`.

### 6.2 HTTP equivalent

- Both routes take `OptionalBearerHeaders`: `authorization?` and `dpop?`. Neither needs the protocol header (`environmentHttp.ts:101-104,819-834`).
- `GET /api/projects` (scope orchestration:read, `apps/server/src/project/http.ts:48`) returns `{"projects":[Project…],"updatedAt":"…"}` (`packages/contracts/src/project.ts:202-205`).
  - **[corrected]** Project fields: `id, title, workspaceRoot, repositoryIdentity?, faviconPath?, projectIcon?, defaultModelSelection, defaultThreadEnvMode?, autoPull?, scripts, trackedFolders?, pinnedAt?, archivedAt?, createdAt, updatedAt, deletedAt` (`project.ts:180-199`).
  - To find a project, match `workspaceRoot` among entries with `deletedAt === null`. The CLI uses the same check (`cli/project.ts:443-446`).
- `POST /api/projects/mutate` returns the created `Project` (`environmentHttp.ts:828-833`). The client chooses both ids (`packages/contracts/src/project.ts:242-248,208-215`):
  ```json
  {"type":"project.create","commandId":"<uuid>","projectId":"<uuid>","title":"ticketry-main","workspaceRoot":"/abs/normalized/path"}
  ```
  - Optional fields: `createWorkspaceRootIfMissing`, `defaultModelSelection`, `scripts`, `trackedFolders`.
  - **[corrected]** Scopes come from `requiredScopesForProjectMutation` (`project/http.ts:59-60`). That is orchestration:operate only, plus settings scopes when `scripts` is sent (`settings.ts:2166-2178`).
  - **[corrected]** `project.create` cannot set `defaultThreadEnvMode`; only `project.update` can (`project.ts:208-238`).
- Differences from the CLI:
  - The HTTP route does not run the CLI's path normalization or folder discovery, so send an absolute, normalized root.
  - Re-adding an archived project uses `project.update` with `archived:false` (`cli/project.ts:480-487`).
- **Not found:** whether `project.create` is deduplicated by `commandId`. To make it safe to repeat, look up the project first, then create.
- **[corrected]** An equivalent RPC exists with tag `projects.mutate` (`rpc.ts:523,1786`), scope orchestration:operate (`RpcAuthorization.ts`, entry `WS_METHODS.projectsMutate`).

### 6.3 environmentId

- `GET /.well-known/t3/environment` returns an `ExecutionEnvironmentDescriptor` (`environmentHttp.ts:586-590`; `packages/contracts/src/environment.ts:241-250`):
  ```json
  {"environmentId":"…","label":"…","platform":…,"serverVersion":"…","orchestrationProtocolVersion":2,"databaseMigration":…,"capabilities":…}
  ```
- The handler returns `serverEnvironment.getDescriptor` (`apps/server/src/http.ts:425-433`).
- The id is a UUIDv4 created on first start and stored in `<stateDir>/environment-id` (`apps/server/src/config.ts:177`; `apps/server/src/environment/ServerEnvironment.ts:159-181`, generated at `:165`). (Not re-checked.)
- **Inferred, partly checked:** the descriptor route needs no auth.
  - Its endpoint declares no `headers` and no `.middleware(EnvironmentAuthenticatedAuth)` (`environmentHttp.ts:586-590`).
  - The top-level `EnvironmentHttpApi` is a plain `.add(...)` chain with no API-wide middleware (`environmentHttp.ts:1112-1121`).
  - Server-level HTTP middleware outside the contract was not traced. Sending the bearer header on this fetch anyway costs nothing.

---

## 7. Web client thread URL

- The route is `/_chat/$environmentId/$threadId` (`apps/web/src/routes/_chat.$environmentId.$threadId.tsx:4`). `_chat` is a pathless layout, so the public URL is:
  ```
  http://<host>:<port>/<environmentId>/<threadId>
  ```
- The legacy `/threads/<environmentId>/<threadId>` redirects there (`apps/web/src/routes/threads.$environmentId.$threadId.tsx:4-7`).
- The web client builds the same path from `payload.environment.environmentId` (`apps/web/src/routes/__root.tsx:410-412`). (Not re-checked.)
- `environmentId` is the descriptor's `environmentId` (§6.3).
- To sign in a browser and open a thread in one step, use `http://<host>:<port>/<environmentId>/<threadId>#token=<pairing credential>`. This is **inferred** (§1.4) and needs a Phase 0 check.

---

## 8. Node ≥22 script outline (built-in `fetch` and `WebSocket` only)

**[corrected]** The outline now keys pending requests with `String(...)`, adds `initialMessage.messageId`, sends the bearer header on the descriptor fetch, and trims the token.

```js
// env: T3_ORIGIN=http://127.0.0.1:<port>  T3_TOKEN=<from `t3 auth session issue --token-only`, trimmed>  PROJECT_ROOT=/abs/path
const O = process.env.T3_ORIGIN, auth = { authorization: `Bearer ${process.env.T3_TOKEN.trim()}` };
const proto = { ...auth, "x-t3-orchestration-protocol": "2" };
const j = async (r) => { if (!r.ok) throw new Error(`${r.status} ${await r.text()}`); return r.json(); };

const { environmentId } = await j(await fetch(`${O}/.well-known/t3/environment`, { headers: auth }));
let { projects } = await j(await fetch(`${O}/api/projects`, { headers: auth }));
let project = projects.find((p) => p.deletedAt === null && p.workspaceRoot === process.env.PROJECT_ROOT);
project ??= await j(await fetch(`${O}/api/projects/mutate`, { method: "POST",
  headers: { ...auth, "content-type": "application/json" },
  body: JSON.stringify({ type: "project.create", commandId: crypto.randomUUID(), projectId: crypto.randomUUID(),
    title: "probe", workspaceRoot: process.env.PROJECT_ROOT }) }));

const { ticket } = await j(await fetch(`${O}/api/auth/websocket-ticket/rpc`, { method: "POST", headers: auth }));
const ws = new WebSocket(`${O.replace(/^http/, "ws")}/ws?orchestrationProtocol=2&wsTicket=${encodeURIComponent(ticket)}`);
let next = 1; const pending = new Map();
ws.onmessage = (ev) => {
  for (const m of [].concat(JSON.parse(ev.data))) {
    if (m._tag === "Pong") continue;
    if (m._tag === "Chunk") { ws.send(JSON.stringify({ _tag: "Ack", requestId: m.requestId })); continue; }
    if (m._tag === "Exit") { const k = String(m.requestId); const p = pending.get(k); pending.delete(k);
      m.exit._tag === "Success" ? p?.res(m.exit.value) : p?.rej(m.exit.cause); }
    else if (m._tag === "Defect") console.error("defect", m);
  }
};
await new Promise((r, e) => { ws.onopen = r; ws.onerror = e; });
const call = (tag, payload) => new Promise((res, rej) => { const id = String(next++);
  pending.set(id, { res, rej }); ws.send(JSON.stringify({ _tag: "Request", id, tag, payload, headers: [] })); });

const threadId = crypto.randomUUID(), commandId = crypto.randomUUID(), messageId = crypto.randomUUID();
const launch = { commandId, threadId, projectId: project.id, title: "probe",
  modelSelection: { instanceId: "claudeAgent", model: "claude-opus-5-5" },
  runtimeMode: "approval-required", interactionMode: "default", workspaceStrategy: { type: "root" },
  creationSource: "server", initialMessage: { messageId, text: "Say hello and stop.", attachments: [] } };
console.log(await call("orchestration.launchThread", launch));   // {threadId, projection, resumed:false, sequence}
console.log((await call("orchestration.launchThread", launch)).resumed); // retry with same ids: replayed (expect true)
console.log(`${O}/${environmentId}/${threadId}`);
const snap = await j(await fetch(`${O}/api/orchestration/threads/${threadId}`, { headers: proto }));
const run = snap.projection.runs.at(-1);
if (run) await call("orchestration.dispatchCommand", { type: "run.interrupt", commandId: crypto.randomUUID(), threadId, runId: run.id });
await call("orchestration.dispatchCommand", { type: "thread.stop", commandId: crypto.randomUUID(), threadId });
await call("orchestration.dispatchCommand", { type: "thread.archive", commandId: crypto.randomUUID(), threadId });
ws.close();
```

**Finding the server origin.** The CLI reads a live origin from `serverRuntimeStatePath` (`runningServer.ts:100,113-115`). That file's format was not examined. Supply `T3_ORIGIN` by hand for Phase 0.

---

## 9. Not found, or inferred only

1. **Client Ping frame:** no literal `{"_tag":"Ping"}` was found. Clients need not ping, because the server sends a Pong every 20 s, with the first one at 20 s.
2. **Request id type on the wire:** tests use strings, plus one numeric id. Effect's `RpcMessage` source is not in the checkout. Key the pending map with `String(...)`.
3. **Node's WebSocket and custom headers:** whether Node's `WebSocket` can set an `Authorization` header on the upgrade was not determined. The recipe uses `wsTicket`.
4. **[corrected, resolved]** Scopes for the upgrade and the ticket mint: neither checks a scope beyond a valid session (`auth/http.ts:253-283,470-497`; `ws.ts:4108,4134`).
5. **`project.create` dedup:** whether it is deduplicated by `commandId` was not found.
6. **Descriptor auth:** no endpoint-level or API-level middleware (`environmentHttp.ts:586-590,1112-1121`). Server-level HTTP middleware was not traced.
7. **Thread deep link:** that `/<env>/<thread>#token=<cred>` authenticates and stays on the thread is inferred from web client code. It needs a runtime check.
8. **Provider instance listing:** no RPC or HTTP route that lists provider instances was traced. The examples assume the default ids `claudeAgent` and `codex`, and a launch fails if the instance is disabled (`ThreadLaunchService.ts:1522-1526`).
9. **Runtime state file format:** the contents of `serverRuntimeStatePath`, which holds the origin, were not examined.
10. **[corrected, resolved]** The error tag is `OrchestrationV2DispatchCommandError` (`orchestrationV2.ts:4676-4684`). Launch failures use `OrchestrationV2ThreadLaunchError` (`orchestrationV2.ts:4704-4714`). Scope failures on either RPC use `EnvironmentAuthorizationError` (`rpc.ts:2294,2430`).
11. **[unverified]** Server→client batching: there is no evidence the server sends JSON arrays. The parser accepts both anyway.
12. **[unverified]** The `Die` cause shape: no literal was found. The decoder should tolerate unknown cause kinds.

## 10. Corrections to the plan (sections 4 and 5)

- **Pairing redirect:** a successful pairing goes to `/` only when it happens on `/pair`. **[corrected]** The success path calls `router.history.replace("/")`, then `flush()`, then `window.location.reload()` (`apps/web/src/routes/pair.tsx:48-50`). The plan's `pair.tsx:23` is the redirect for an already-authenticated visit. A `#token=` on any other path is exchanged in place (`apps/web/src/environments/primary/auth.ts:360-407`).
- **Thread status:** the thread-detail projection has no thread status. Use the shell snapshot's `ThreadShell.status` (`orchestrationV2.ts:2502-2505`), or derive status from `projection.runs[].status`.
- **WebSocket protocol version:** it is sent as the query parameter `orchestrationProtocol=2`. A missing value gets HTTP 426 (`ws.ts:4095-4104`). The `x-t3-orchestration-protocol: 2` header is required on the HTTP orchestration snapshot routes (`environmentHttp.ts:106-110`).
- **Retry ids:** a launch retry must reuse both `commandId` and `threadId`. **[corrected]** The same `threadId` with a new `commandId` fails on the wire as `OrchestrationV2ThreadLaunchError` with `threadIdTaken: true` (`ws.ts:2451-2459`). Internally that is `OrchestratorThreadAlreadyExistsError` (`Orchestrator.ts:259-266,4333-4339`).
- **Default workspace mode:** the plan's "no workspace means the project's `defaultThreadEnvMode`" path cannot be set at `project.create`. It needs a `project.update` (`packages/contracts/src/project.ts:208-238`).
