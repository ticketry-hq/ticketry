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
- **Scopes:**
  - With no `--scope`, the session gets `AuthStandardClientScopes` (`packages/contracts/src/auth.ts:156-173`): orchestration:read, orchestration:operate, settings:write, providers:manage, environment:maintain, preview:operate, diagnostics:read, terminal:read, terminal:operate, source-control:write, filesystem:read, filesystem:write, relay:read, access:read, access:write, relay:write.
  - Passing `--scope` replaces that whole set (`apps/server/src/cli/authScopes.ts:4-11`). The grantable literals are listed at `packages/contracts/src/auth.ts:31-50,75-77`.
  - Least privilege for this recipe: `--scope orchestration:read --scope orchestration:operate`.
    - `orchestration.dispatchCommand` and `orchestration.launchThread` need orchestration:operate (`apps/server/src/auth/RpcAuthorization.ts:47,65`).
    - Thread and shell snapshots need orchestration:read (`apps/server/src/orchestration-v2/http.ts:192,205`).
    - Project mutations need orchestration:operate (`packages/contracts/src/settings.ts:2166-2178`).
    - **Inferred:** that these two scopes are enough comes only from the per-method checks above. I did not trace whether the `/ws` upgrade or the ticket mint requires a scope of its own.
- **Output** (`apps/server/src/cliAuthFormat.ts`):
  - `--token-only` prints the token followed by a newline (`:120-122`).
  - `--json` prints:
    ```json
    {"sessionId":"…","token":"…","method":"bearer-access-token","scopes":["orchestration:read","orchestration:operate"],"subject":"cli-issued-session","client":{…},"expiresAt":"…"}
    ```
    (`:124-138`)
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

`authenticateWebSocketUpgrade` is at `EnvironmentAuth.ts:1584-1636`. The upgrade query schema is `{wsTicket?, dpop?}` (`:693-697`).

1. **Ticket (recommended).** Mint a ticket over authenticated HTTP:
   ```
   POST /api/auth/websocket-ticket/rpc
   Authorization: Bearer <token>
   ```
   - Route: `packages/contracts/src/environmentHttp.ts:623-628`. The use segment is `"rpc"` or `"media"` (`packages/contracts/src/auth.ts:265-268`).
   - Handler: `apps/server/src/auth/http.ts:470-497`. The rationale is at `auth/http.ts:163-167`: a browser WebSocket cannot set headers.
   - A bare `POST /api/auth/websocket-ticket` (`environmentHttp.ts:616-621`) returns a ticket valid for both uses (`auth.ts:259-264`).
   - Response: `{"ticket":"<payload>.<sig>","expiresAt":"<ISO>"}` (`auth.ts:253-256`). Default lifetime is 5 minutes (`SessionStore.ts:493,1054`).
   - Pass it as `?wsTicket=<ticket>`. On a `/ws` upgrade the ticket's audience must be `rpc` (`EnvironmentAuth.ts:1584-1636`).
   - **Reuse:** verification is stateless. `verifyWebSocketToken` checks the signature and expiry, then looks up the session and rejects it only if the session is unknown, expired or revoked. It does not consume or record the ticket (`SessionStore.ts:1086-1153`). A ticket can therefore be reused for reconnects until it expires. Minting a fresh ticket per connect is simpler and also valid.
2. **Fallback.** Without `wsTicket`, the upgrade goes through `authenticateRequest`. A cookie or an `Authorization: Bearer` header on the upgrade request is accepted (`EnvironmentAuth.ts:1584-1636`).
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
  - On `/pair`, a token is treated as explicit pairing (`auth.ts:362-370`). Success calls `location.replace("/")` and reloads (`apps/web/src/routes/pair.tsx:48-53`). An already-authenticated visit to `/pair` redirects to `/` (`pair.tsx:18-24`).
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
  - The constant `ORCHESTRATION_PROTOCOL_QUERY_PARAM = "orchestrationProtocol"` is at `packages/contracts/src/environment.ts:14-17`.
  - If the parameter is missing or wrong, the server answers HTTP 426 with `{"code":"orchestration_protocol_incompatible","message":…,"orchestrationProtocolVersion":2}` (`ws.ts:4095-4104,899-904`).
  - The header form `x-t3-orchestration-protocol` (`environment.ts:14-17`) is what the HTTP snapshot routes use (§5).
- **Optional query parameters:**
  - `clientCapabilities` (`environment.ts:20-24`; `ws.ts:906-912`).
  - Analytics parameters such as `clientSurface`, `clientAppVersion`, `clientDeviceType` and `clientOs` (`ws.ts:928-937`).
  - **Do not set `frameParts`.** It turns on splitting of large frames (`ws.ts:4213-4222`; `packages/shared/src/socketFrameParts.ts:6`).
- **Server setup:** `RpcServer.make(ServerWsRpcGroup, {disableTracing:true, disableFatalDefects:true})` with `RpcSerialization.layerJson` (`ws.ts:4067-4070,4128-4164`). Effect 4.2.0 is pinned at `pnpm-workspace.yaml:77`. Every frame is a JSON text message.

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
| server→client | Heartbeat: `{"_tag":"Pong"}`, every 20 s | `apps/server/src/socketHeartbeat.ts:7-10,13-27` |
| server→client | A frame with `_tag:"Defect"` exists | `session.test.ts:744` |

**Ack.**
- Streaming RPCs (`subscribe*`) wait for an Ack before sending more. In `ws.test.ts:1379-1391`, the test takes the first chunk of `subscribeAuthAccess`, writes `{_tag:"Ack",requestId}`, and only then receives more.
- Windowed terminal output streams are the exception: the server acknowledges those itself and filters client Acks (`apps/server/src/terminal/OutputProtocol.ts:90-141`).
- Rule: send an Ack after every Chunk. On the exempt streams the extra Ack is harmlessly filtered.
- This recipe's calls, `launchThread` and `dispatchCommand`, are unary. They return a single Exit and need no Ack.

**Ping.**
- No client `{"_tag":"Ping"}` literal was found. The heartbeat comment refers to client pings (`socketHeartbeat.ts:5-6`), and the client gives up after 15 s with no frame (`packages/client-runtime/src/rpc/protocol.ts:11-13`).
- The server's 20 s Pong keeps the connection alive, so the script does not need to send pings. Unsolicited Pongs should be ignored (`socketHeartbeat.ts:9`).

**Request ids.**
- Use decimal strings (`"1"`, `"2"`, …). Tests use string ids: `RpcMessage.RequestId("config")` at `ws.test.ts:1175` and `"1"`/`"2"` at `OutputProtocol.test.ts:71,225-227`. One test uses a numeric id (`commands.performance.test.ts:71`).
- **Not found:** the authoritative wire type, which lives in Effect's own encoder.

**Batching.** One text frame may carry either a single message object or a JSON array of messages (`scripts/scenarios/reopening-browser-keeps-the-newer-thread.e2e.ts:50-58`). The parser must accept both.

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
The dispatch reply `{sequence}` is at `ws.ts:2212`. The error mapping is at `ws.ts:2213-2223`. The error's `_tag` here is **inferred** from its class name.

---

## 3. `orchestration.launchThread`

- **Tag:** `orchestration.launchThread` (`packages/contracts/src/orchestrationV2.ts:4298-4322`; RPC at `packages/contracts/src/rpc.ts:2427-2431`).
- **Scope:** orchestration:operate (`RpcAuthorization.ts:65`).

### 3.1 Input `OrchestrationV2ThreadLaunchInput` (`orchestrationV2.ts:4369-4389`)

| field | req | type |
|---|---|---|
| `commandId` | yes | CommandId: a trimmed, non-empty branded string. Any string works; use a UUID (`packages/contracts/src/baseSchemas.ts:313-332`). |
| `projectId` | yes | ProjectId (§6) |
| `title` | yes | TrimmedNonEmptyString |
| `modelSelection` | yes | `{instanceId, model, options?}`. The legacy key `provider` is accepted in place of `instanceId` (`packages/contracts/src/modelSelection.ts:9-51`). |
| `runtimeMode` | yes | `"approval-required" \| "auto-accept-edits" \| "auto" \| "full-access"` (`packages/contracts/src/providerPolicy.ts:25-32`) |
| `interactionMode` | yes | `"default" \| "plan"` (`providerPolicy.ts:45-47`) |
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
  "initialMessage":{"text":"Say hello and stop.","attachments":[]}
}}
```

### 3.3 Minimal Codex launch
```json
{"_tag":"Request","id":"2","tag":"orchestration.launchThread","headers":[],"payload":{
  "commandId":"9c1d…","threadId":"e7a0…","projectId":"<projectId>","title":"CODING-1234 codex probe",
  "modelSelection":{"instanceId":"codex","model":"gpt-6-astra"},
  "runtimeMode":"approval-required","interactionMode":"default",
  "workspaceStrategy":{"type":"existing_worktree","worktreePath":"/abs/path/to/worktree"},
  "initialMessage":{"text":"Say hello and stop.","attachments":[]}
}}
```

### 3.4 Reply and server behavior

**Success value:** `OrchestrationV2ThreadLaunchResult` = `{"threadId":"…","projection":{…§5.3…},"resumed":false,"sequence":123}` (`orchestrationV2.ts:4392-4398`). Older servers omit `sequence`.

The WebSocket handler (`ws.ts:2367-2450`) does the following:
- Stamps `createdBy:"user"` and `creationSource: input.creationSource ?? "web"`.
- Rewrites the strategy with `resolveClientWorkspaceStrategy`. A `worktree` request on a non-git project with no task plan becomes `root` (`ThreadLaunchService.ts:1912-1921`).
- Runs `checkWorktreeBase`.
- Maps the reply's projection through `projectThreadProjectionForWire`.

The launch flow (`apps/server/src/orchestration-v2/ThreadLaunchService.ts:1500-1808`):
- It dispatches `thread.create` under `commandId`, with the initial message folded in (`:1607-1643`).
- If that created no run, it dispatches the message separately under commandId `<commandId>:initial-message` (`:1669-1697`).
- A `root` strategy is rewritten only for the scratch project (`:1563-1578`; `apps/server/src/project/ManagedProjectFolders.ts:370-383`).
- The flow is `Effect.uninterruptible`, so a dropped socket does not abort a launch already underway (`:1805-1807`).

**Deduplication:**
- Workspace preparation is reserved per commandId (`ThreadLaunchService.ts:1426-1437,1716`). The flow reads the receipt for `commandId` (`:1521,436-439`). With no `threadId`, it recovers the threadId from an accepted `thread.create` receipt (`:1528-1557`).
- In the Orchestrator (`apps/server/src/orchestration-v2/Orchestrator.ts`), `dispatchCommandWithReceipt` looks up `commandReceipts.getByCommandId` and replays a hit (`:17618-17643`). `replayCommandReceipt` (`:17566-17612`) then:
  - raises `OrchestratorCommandPreviouslyRejectedError` if the earlier command was rejected;
  - raises `OrchestratorCommandIdConflictError` if the receipt's threadId differs from the request's;
  - otherwise returns `{sequence: receipt.resultSequence, storedEvents, replayed:true}`.
  - A committed receipt found on the second write path also yields `replayed:true` (`:17843-17907`).
- `resumed` is `true` when the initial message was already accepted or the claim was replayed (`ThreadLaunchService.ts:1797-1800`).
- **Rule for Ticketry:** a retry must reuse the same `commandId` and the same `threadId`. A retry that keeps the `threadId` but uses a new `commandId` fails with `OrchestratorThreadAlreadyExistsError` ("Thread X already exists. Use a new thread id.", `Orchestrator.ts:259-266,4333-4340`). Tombstoned thread ids stay reserved.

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

**`runtime-request.respond`**, for approvals (`orchestrationV2.ts:3892-3901`). `decision` is one of `"accept"|"acceptForSession"|"acceptAlways"|"decline"|"cancel"` (`providerPolicy.ts:58-64`).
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
  - `pendingRuntimeRequest`: `{id, kind, createdAt, blocking?, userOnly?}` (`:2508-2516`).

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
- `GET /api/projects` (scope orchestration:read, `apps/server/src/project/http.ts:48`) returns `{"projects":[Project…],"updatedAt":"…"}` (`packages/contracts/src/project.ts:203-206`).
  - Project fields: `id, title, workspaceRoot, defaultModelSelection, scripts, trackedFolders?, pinnedAt?, archivedAt?, createdAt, updatedAt, deletedAt` (`project.ts:181-200`).
  - To find a project, match `workspaceRoot` among entries with `deletedAt === null`. The CLI uses the same check (`cli/project.ts:443-446`).
- `POST /api/projects/mutate` (scope orchestration:operate, `project/http.ts:59-60`; `settings.ts:2166-2178`) returns the created `Project`. The client chooses both ids (`project.ts:242-248,209-216`):
  ```json
  {"type":"project.create","commandId":"<uuid>","projectId":"<uuid>","title":"ticketry-main","workspaceRoot":"/abs/normalized/path"}
  ```
  Optional fields: `createWorkspaceRootIfMissing`, `defaultModelSelection`, `scripts`, `trackedFolders`.
- Differences from the CLI:
  - The HTTP route does not run the CLI's path normalization or folder discovery, so send an absolute, normalized root.
  - Re-adding an archived project uses `project.update` with `archived:false` (`cli/project.ts:480-487`).
- **Not found:** whether `project.create` is deduplicated by `commandId`. To make it safe to repeat, look up the project first, then create.
- An equivalent RPC exists: `rpc.ts:1787` takes a `ProjectMutation` payload. I did not trace its tag.

### 6.3 environmentId

- `GET /.well-known/t3/environment` returns an `ExecutionEnvironmentDescriptor` (`environmentHttp.ts:586-590`; `packages/contracts/src/environment.ts:241-250`):
  ```json
  {"environmentId":"…","label":"…","platform":…,"serverVersion":"…","orchestrationProtocolVersion":2,"databaseMigration":…,"capabilities":…}
  ```
- The handler returns `serverEnvironment.getDescriptor` (`apps/server/src/http.ts:425-433`).
- The id is a UUIDv4 created on first start and stored in `<stateDir>/environment-id` (`apps/server/src/config.ts:177`; `apps/server/src/environment/ServerEnvironment.ts:159-181`, generated at `:165`).
- **Inferred:** the descriptor route needs no auth. Its endpoint declares no `headers` and no `.middleware(EnvironmentAuthenticatedAuth)`, unlike the project and orchestration routes (`environmentHttp.ts:777+,819+`). I did not check for a global auth middleware.

---

## 7. Web client thread URL

- The route is `/_chat/$environmentId/$threadId` (`apps/web/src/routes/_chat.$environmentId.$threadId.tsx:4`). `_chat` is a pathless layout, so the public URL is:
  ```
  http://<host>:<port>/<environmentId>/<threadId>
  ```
- The legacy `/threads/<environmentId>/<threadId>` redirects there (`apps/web/src/routes/threads.$environmentId.$threadId.tsx:4-7`).
- The web client builds the same path from `payload.environment.environmentId` (`apps/web/src/routes/__root.tsx:410-412`).
- `environmentId` is the descriptor's `environmentId` (§6.3).
- To sign in a browser and open a thread in one step, use `http://<host>:<port>/<environmentId>/<threadId>#token=<pairing credential>`. This is **inferred** (§1.4) and needs a Phase 0 check.

---

## 8. Node ≥22 script outline (built-in `fetch` and `WebSocket` only)

```js
// env: T3_ORIGIN=http://127.0.0.1:<port>  T3_TOKEN=<from `t3 auth session issue --token-only`>  PROJECT_ROOT=/abs/path
const O = process.env.T3_ORIGIN, auth = { authorization: `Bearer ${process.env.T3_TOKEN}` };
const proto = { ...auth, "x-t3-orchestration-protocol": "2" };
const j = async (r) => { if (!r.ok) throw new Error(`${r.status} ${await r.text()}`); return r.json(); };

const { environmentId } = await j(await fetch(`${O}/.well-known/t3/environment`));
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
    if (m._tag === "Exit") { const p = pending.get(m.requestId); pending.delete(m.requestId);
      m.exit._tag === "Success" ? p?.res(m.exit.value) : p?.rej(m.exit.cause); }
    else if (m._tag === "Defect") console.error("defect", m);
  }
};
await new Promise((r, e) => { ws.onopen = r; ws.onerror = e; });
const call = (tag, payload) => new Promise((res, rej) => { const id = String(next++);
  pending.set(id, { res, rej }); ws.send(JSON.stringify({ _tag: "Request", id, tag, payload, headers: [] })); });

const threadId = crypto.randomUUID(), commandId = crypto.randomUUID();
const launch = { commandId, threadId, projectId: project.id, title: "probe",
  modelSelection: { instanceId: "claudeAgent", model: "claude-opus-5-5" },
  runtimeMode: "approval-required", interactionMode: "default", workspaceStrategy: { type: "root" },
  creationSource: "server", initialMessage: { text: "Say hello and stop.", attachments: [] } };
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

1. **Client Ping frame:** no literal `{"_tag":"Ping"}` was found. Clients need not ping, because the server sends a Pong every 20 s.
2. **Request id type on the wire:** tests use strings, plus one numeric id. Effect's `RpcMessage` source is not in the checkout.
3. **Node's WebSocket and custom headers:** whether Node's `WebSocket` can set an `Authorization` header on the upgrade was not determined. The recipe uses `wsTicket`.
4. **Scopes for the upgrade and ticket mint:** whether `/ws` or the ticket mint requires a scope beyond a valid session was not traced.
5. **`project.create` dedup:** whether it is deduplicated by `commandId` was not found.
6. **Descriptor auth:** "`/.well-known/t3/environment` needs no auth" is inferred from the endpoint definition. A global middleware was not checked.
7. **Thread deep link:** that `/<env>/<thread>#token=<cred>` authenticates and stays on the thread is inferred from web client code. It needs a runtime check.
8. **Provider instance listing:** no RPC or HTTP route that lists provider instances was traced. The examples assume the default ids `claudeAgent` and `codex`, and a launch fails if the instance is disabled (`ThreadLaunchService.ts:1522-1526`).
9. **Runtime state file format:** the contents of `serverRuntimeStatePath`, which holds the origin, were not examined.
10. **Error tag:** the `_tag` string of the `OrchestrationV2DispatchCommandError` failure is inferred from its class name.

## 10. Corrections to the plan (sections 4 and 5)

- **Pairing redirect:** a successful pairing goes to `/` only when it happens on `/pair` (`apps/web/src/routes/pair.tsx:48-53`). A `#token=` on any other path is exchanged in place (`apps/web/src/environments/primary/auth.ts:360-407`).
- **Thread status:** the thread-detail projection has no thread status. Use the shell snapshot's `ThreadShell.status` (`orchestrationV2.ts:2502-2505`), or derive status from `projection.runs[].status`.
- **WebSocket protocol version:** it is sent as the query parameter `orchestrationProtocol=2`. A missing value gets HTTP 426 (`ws.ts:4095-4104`). The `x-t3-orchestration-protocol: 2` header is required on the HTTP orchestration snapshot routes (`environmentHttp.ts:106-110`).
- **Retry ids:** a launch retry must reuse both `commandId` and `threadId`. The same `threadId` with a new `commandId` fails with `OrchestratorThreadAlreadyExistsError` (`Orchestrator.ts:259-266,4333-4340`).
