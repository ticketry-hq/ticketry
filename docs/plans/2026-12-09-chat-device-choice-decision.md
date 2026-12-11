# Choosing which device runs a chat: decision (CDN-3615)

PathFind for story CDN-3613 ("Chat tab keeps T3's thread sidebar and lets the
person choose which device runs a prompt"). Written 2026-12-09 against branch
`feature/t3-chat-host-phase0` (Phase 6 built, S1–S9) and T3 `0.1.14` read at
commit `d0773a65`.

Evidence: [`spec/ticket3--71007798/T3615--figure-out-how-the-person-chooses-which/evidence/`](../../spec/ticket3--71007798/T3615--figure-out-how-the-person-chooses-which/evidence/)
(probe script, its output and two screenshots; `spec/` is git-ignored, so they
stay in the local design directory).

## Decision

**Option A.** The person chooses the device when Ticketry launches a chat. The
choice extends Ticketry's existing launch-time host choice: the run-host menu
on Run item and Run now, the composer's host select, and Settings > Default
host. T3's own machine picker (option B) is not used.

Devices offered: **the built-in chat host and the attached T3 Code server,
both on this Mac.** Linked environments on other machines are not offered.

Ticketry keeps **both environments connected at once**. A run stays on the
environment it started on (Phase 6 S1, unchanged in spirit).

## Answers

### 1. Where is the choice made? At launch, in Ticketry (A)

- **T3's picker cannot do this job.** It renders only on an unsent new-thread
  draft (`ChatView.tsx:1520-1531`: `canChangeEnvironment` needs
  `draftId !== null` and an unlocked thread). Every chat tab Ticketry opens is
  a thread Ticketry already started. The tab's route lock also hides any draft
  route.
- **A thread started from T3's page is not a Ticketry run.** It has no
  `agent_runs` row, no per-run MCP server, no watch and no recovery. A device
  chosen there therefore never reaches Ticketry's launch path.
- **T3's picker lists only environments in that page's own connection
  catalog.** See answer 4: in the chat view that catalog holds one server.
- **(A) fits Phase 6 S1.** The launch writes `t3_environment_id` together with
  the thread id (`launch_participant.rs`). Watch, recovery and cleanup already
  read runs by environment id.

### 2. Which devices are offered? Built-in and attached T3 Code, on this Mac

| Device | Offered | How it is found and signed in to |
| --- | --- | --- |
| Built-in chat host | Yes, when installed (Phase 5) | Ticketry starts it. It signs in with `t3 auth` sessions against its own home, as today. |
| Attached T3 Code | Yes, once connected | A pasted pairing link, as in Phase 6 D9 and S3. It is found again on another port by the S9 search. |
| Linked environments on other machines | **No** | Not offered. See the reasons below. |

Why other machines are out:

- **The per-run MCP server is a local command.** A ticket run's server entry
  is `ticketry-hook mcp --data-dir <local dir> --agent-run-id <id>`
  (`run_grant.rs`). It talks to `<data-dir>/mcp.sock`. A T3 server on another
  machine would run that command on its own disk, where neither the hook nor
  the socket exists.
- **The run's folder is local.** `t3_project` sends the local worktree path as
  the project's `workspaceRoot`.
- **Phase 6 forbids it.** D10 allows only `127.0.0.1:<port>`, and the plan's
  non-goals include "an attached server on another machine".

A remote device would need a remote MCP transport and a worktree on that
machine. That is a separate story. T3's server-side `peerLinks` capability
(seen in the 0.1.14 descriptor) is the place to start it.

**When only one chat device is present, nothing changes on screen.** The
run-host menu stays "Run in terminal / Run in chat". Device names appear only
when two chat devices are present.

### 3. Can Ticketry hold more than one environment at once? Yes, with these changes

**Proved at runtime:** one browser data store, signed in to two T3 0.1.14
servers on ports 47351 and 47352, held both sessions. Their cookies were
`t3_session_47351_…` and `t3_session_47352_…`. Each server's draft page still
worked. The chat views share one `CHAT_DATA_STORE`, so two environments'
sign-ins can live side by side in it.

This was proved in Chromium (Playwright). WKWebView follows the same cookie
rules (host-scoped, distinct names), but the check in a real chat view belongs
to CDN-3617.

**Implementation adjustment:** shipped chat views use a named WK store per Ticketry data
directory and environment. This keeps an old port's cookies out of another environment even if
the port is reused. The macOS 14 gate already used by native Chat applies to these stores. After
this change the first view uses the normal pairing flow to sign in again. Disconnect closes that
environment's views, clears its browsing data through an awaited WebKit callback, and removes
the named store. Clearing before removal matters because WebKit can retain a deleted store’s
cookies in its network process while another view is open. A hidden native check linked the
production clearing callback, cleared two synthetic port cookies on one environment, and
preserved the other environment’s open view and cookie.

What the Phase 6 rules need:

| Rule | Today | Change |
| --- | --- | --- |
| **S1** Runs belong to an environment | Watch (`live_runs`, `ended_runs`), recovery and cleanup filter by *the current* environment id. A run of the other environment is refused `otherServer`. | Filter by **each connected environment** instead. One watcher, recovery pass and cleanup pass runs per environment, each with its own id. `thread_for_run`'s "another environment" answer becomes the result for an *unknown or disconnected* environment only. A run is still never ended, cleaned or retried against an environment other than its own. |
| **D20** Credentials only after the descriptor's `environmentId` matches | One record (`attached-server.json`) and one poll. | It stays per environment, and each environment's poll checks its own record's id. The built-in host keeps its own-home id check. The S9 search adopts a port only for its own record's id, so it can never adopt the built-in server, whose id differs. |
| **D16** Launch mode read once per launch | The launch mode alone picks one host. | **Removed.** There is no launch mode: each present device is connected. `server-mode.json` is retired. |
| **D17** Switching needs a restart | `set_mode` and the switch-pending flag refuse Chat launches until restart. | **Removed.** Connect and Disconnect apply at once. Disconnect is still refused while *that environment's own* blocking work exists. Blocking work is already per environment in `blocking_work`. |
| **D11** An attached launch starts no built-in supervisor | Exclusive. | Both run side by side. D11's "never start, stop or signal the user's server" still holds for the attached one. |
| **D13** Run-server names | `ticketry-r<n>` built-in, `tk<tag>r<n>` attached, chosen per `HostAccess`. | Unchanged. The two servers are different, so the names cannot collide. However, `t3_run_servers` has no environment column. Each environment's reconcile and cleanup must select rows by its own name scheme (or a new `t3_environment_id` column), never every row. |
| **D18** Phone panel | In an attached launch, the panel sends the person to T3 Code. | The panel serves the built-in host when it is present. The D18 sentence shows only when the attached server is the only chat device. |

Single-host seams that become per environment:

- `ChatHostSlot` holds one `RunHost`. It should hold a router. The router
  dispatches run-scoped calls (`end_and_confirm`, `standing`, `deliver`,
  `live_runs`) by the run's `t3_environment_id`, and dispatches
  `preparation_participant` and `start` by the environment the launch chose.
- `ChatEndpointSource` (desktop `agent_chat/state.rs`) picks one source. It
  becomes a map from environment id to endpoint. A chat view is built from its
  run's environment. The route lock and navigation lock already take the
  endpoint's own environment id and origin.
- `chat-host-status` and `agent_chat_server_read` report one host. They report
  one row per environment.
- **Disconnect clears the whole `CHAT_DATA_STORE`** (`server_commands.rs`,
  `remove_data_store`). With two environments, that would sign the built-in
  views out too. It must delete only the disconnected origin's
  `t3_session_<port>…` cookies and close only that environment's views.
- The launch request carries no environment. `ChosenRunHost`,
  `ComposerHostChoice`, `desktop_launch_default_coding_agent` and the
  composer's launch gain an optional chat-device field. Rust resolves an
  absent field from a new stored default chat device beside the existing
  `default_host` (`instant_launch.rs`).

### 4. Runtime check: does T3's picker list more than one server? No

Shown with the evidence probe:

- **Two scratch servers, one data store.** Each draft page showed one machine,
  as a plain label with no menu.
- **The saved-environment catalog was empty on both origins.** It is IndexedDB
  `t3code:connection-runtime`, store `catalog`.

The source agrees:

- `useEnvironments()` lists the primary environment, rebuilt from the page's
  own origin, plus saved Bearer, Relay or SSH targets.
- Those saved targets live in that **origin's** IndexedDB, and the store is per
  port. A sign-in cookie never adds a catalog entry.
- `useLogicalProjectEnvironments` shows a choice only when more than one
  environment has the active project (`hasMultipleEnvironments`).

So in a chat view the picker never offers a second device, unless someone uses
T3's own Settings > Connections inside the view to add one. Ticketry should not
rely on that.

### 5. The restored sidebar lists every thread: no filter; route clicks to tabs

- **T3 has no allowlist filter.** It has no query parameter. Its project scope
  (`sidebarProjectScopeKeys` in `t3code:ui-state:v1`) widens back to all
  projects when the route is outside it. `hideTaggedThreads` is a tag
  blocklist. Hiding rows by thread id in the init script would be a brittle
  per-version patch. **Do not filter.**
- **Built-in server:** almost every thread there is a Ticketry run or
  Conversation. Child threads of a run can appear too (`child_threads.rs`).
  This was not checked on a live server. The list is mostly Ticketry's already.
- **Attached server:** the list is the person's whole T3 Code list. That is the
  Phase 6 goal ("one thread list").
- **A click on another thread** is still caught by the route lock, so the tab
  stays bound to its run. The rest of this point is *proposed for CDN-3616*;
  unlike answer 4, it is not proven:
  - The lock publishes the path it was asked to go to. Today it does not
    record it.
  - The route guard **selects that run's chat tab** when the thread belongs to
    a Ticketry run of the same environment. Otherwise the view snaps back with
    no state change.
  - The lock sees only `pushState`, `replaceState` and `popstate`, so it cannot
    tell a sidebar click from other drift. CDN-3616 designs how drift counting
    stops repeated clicks from reading as "wandered" or "bounced".
- **New threads** are started through Ticketry (decision A). T3's sidebar
  **New thread** buttons and project "+" are hidden, along with the
  command-palette "new thread in" entry if it is reachable.
- **Narrow widths:** below 768 px, T3 turns the sidebar into a closed sheet
  overlay whose state is not saved. Keep T3's behaviour.
- **`mod+b`** toggles the sidebar again only if it does not clash with a
  Ticketry chord. CDN-3616 checks this.

## How this maps onto the existing tasks

| Task | What this decision fixes for it |
| --- | --- |
| CDN-3616 Show T3's thread sidebar | Not blocked by this note. It carries answer 5: no filter, route-lock clicks to tabs, new-thread controls hidden, T3's narrow-width sheet kept, palette tokens on the sidebar. |
| CDN-3617 Keep more than one environment connected | Answer 3 is its change list: per-environment S1, D20, watcher, cleanup and recovery; D16 and D17 removed; the router in `ChatHostSlot`; endpoint map; environment-scoped WK stores and disconnect cleanup; `t3_run_servers` by scheme. Prove it in a real chat view (WKWebView) too. |
| CDN-3618 Manage chat devices in Settings > Conversations | The **Chat server** choice becomes a device list: the built-in host (install state) and T3 Code (Connect / Disconnect), with no restart sentence. Add the default chat device here. |
| CDN-3619 Choose the device when launching a chat | It extends the run-host menu, the composer host select and the Default host. Device names appear only when two chat devices are present. The launch carries the chosen environment id. |
| CDN-3620 Show which device a chat runs on | The run badge and tab name the device, for example "T3 Code" or "Built-in". The offline state replaces `otherServer` with a recovery action. |

No new tasks are needed. Other-machine devices are a separate story if wanted.

## Testing decisions

- Test external behaviour at the highest existing seams. Rust uses the chat
  host crate with two `FakeServer`s, one per environment, following
  `attached_launch_tests`, `blocking_work_tests`, `run_cleanup_tests` and the
  two-installs-one-server acceptance overhaul-942. Do the same through the
  `ChatHostSlot` router: a cleanup, recovery or end on one environment never
  touches the other.
- Frontend: vitest-rendered states of the run-host menu, composer select and
  Settings device list, following the S7 tests in
  `features/agent-chat/server-mode/`.
- The `agent-chat` feature suite, `studio/e2e/features/agent-chat.spec.ts`,
  and the feature map entry change with each task.
- Proposed seams, not confirmed with the person: the `ChatHostSlot` router
  (Rust) and the launch request's chat-device field (page to Rust). Confirm
  them when CDN-3617 starts.

## Out of scope

- Devices on other machines (remote MCP transport, remote worktrees).
- Moving a running chat to another device. A run stays on its environment.
- Filtering T3's sidebar.
- T3's own load balancing ("Auto balance") and "Add to another machine".

## Open items

- Full Ticketry check with two pinned T3 Code sign-ins, a port move and scoped Disconnect (CDN-3617).
- Whether `mod+b` clashes with a Ticketry chord (CDN-3616).
- The default chat device when the default is missing or offline: proposed to
  be refused `chat_host_unavailable`, as Phase 6 does for an attached host
  that is down, never silently sent to the other device.
