# Run presence on another Mac

CDN-3688 and CDN-3690 add owner identity, read-only remote run summaries and
live badge updates through the existing status holding.

## Current interaction

A ticket can display several distinct chat tabs and mark its Workflow chat.
The tabs and badges currently assume the local runtime owns every displayed
run. Reusing the local End, focus or cleanup affordances for a remote
summary would promise an action this Mac cannot perform. A stale remote
badge would otherwise read the same as a connected one.

## State table

| Run and connection | Visible state | Available action |
| --- | --- | --- |
| Local chat | Existing lifecycle and Workflow mark, plus recorded Person and Mac when known | Existing local End and chat actions |
| Connected remote chat | Distinct tab with recorded Person, Mac, lifecycle and Workflow mark | Inspect its summary in this slice |
| Unreachable remote chat | Same tab and last lifecycle, marked Last known, with the owning Mac named | Keep the summary visible for reconnect |
| Remote terminal | Mac name and lifecycle only. Last known appears when disconnected | Read its status on the ticket |
| Local and remote runs on one ticket | Each run keeps its own identity and state | Ordinary local Add chat remains available |
| Remote Workflow chat would be replaced or used for a Handoff | Refusal names the Mac that owns that Workflow chat | Resume the action on the owning Mac |
| Ticket enters a closed state | Each Mac ends the runs it owns as it observes the ticket closure | Read closed run history |
| Reconnecting | The last accepted summary stays visible until the existing status stream delivers a newer value | Observe the updated badge once caught up |

## Ownership and reuse

- Preserve the local AgentRun used by
  [lifecycle ingress](../../../studio/src-tauri/crates/worktracking/ticketry-runs/src/persistence/lifecycle.rs),
  execution reconciliation and the chat watcher. Capture an allowlisted
  board-run summary addressed by originating Mac and source Agent Run ID.
  The live T3 environment and thread identities describe where that one
  chat can be opened later.
- Reuse the [project run holdings](../../../studio/src-tauri/crates/worktracking/ticketry-runs/src/persistence/queries.rs)
  and [Studio Apollo holding](../../../studio/src/features/agents/status/apolloHolding.ts)
  for initial reads, incremental lifecycle facts and browser reconnect.
  Give remote presentations namespaced holding identities and retain the
  source Agent Run ID for a verified chat connection. No folders,
  provider sessions, tmux sessions or local runtime fields are projected.
- Record the initiating Person when the original run is created. Keep
  historical names when an owning Mac is removed. Launch and transition
  admission query the replicated Workflow ownership while ordinary runtime
  effects continue to target only the local AgentRun table.
- Obtain reachability from the verified link. Keep it local and emit its
  changes through the existing status stream so the badge and tab remain
  in agreement.

Verify two backends with separate runtime tables, multiple runs on the same
ticket, source lifecycle changes, disconnect and reconnect, restart of the
nonowner, and a closed-state update caught up after a partition. Verify the
visible tab and badge in the normal Studio acceptance fixture, including
keyboard access to the remote summary and absence of local End affordances.

## Interaction review

- Tabs keep the same run identity and keyboard navigation as local chats.
  The Person and Mac are visible in the tab label and accessible name.
- Losing the link keeps the last badge and explicitly labels it Last known.
  The freshness update uses the same holding even when no run timestamp changes.
- Remote terminals show the Mac and lifecycle without attachment controls.
  Remote chat summaries have no End or Close control.
- Owner information does not depend on color, and the terminal chip keeps a
  textual state. The existing tab and run launch keyboard behavior still applies.

The browser cases substitute status frames on the public GraphQL API. The
two-board fixture uses the production exchange over an authenticated test link
and provider launch fixtures. Real cross-Mac chat access has a separate proof.
