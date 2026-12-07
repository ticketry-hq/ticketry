## AgentRun / update_agent_run

- Generated capability attempted: Seaography rc.9 AgentRuns generated update and the selective generated mutation helper.
- Exact missing behavior: a required concrete run identity, title trimming and blank rejection, and eligibility checked against the existing private instant launch material and AgentRun scope before a title-only write.
- Why `.graphql` selection/alias/adapter is insufficient: callers cannot enforce protected-field absence or persisted eligibility.
- Why `ColumnOptions`, skips, guards, or `entity_filter` are insufficient: skips can allowlist the title and a filter can scope rows, but the generated update retains optional filters and bulk semantics. It cannot bind a required single identity.
- Why a database constraint/default and SeaORM lifecycle hooks are insufficient: generated update bypasses before-save hooks; a simple column constraint cannot bind the concrete identity or check private launch material eligibility.
- Create-one safety: private; arbitrary creation would bypass launch preparation and lifecycle ownership.
- Create-batch safety: private for the same reason, compounded across runs.
- Update safety: generated update remains private; only the restricted title input is public.
- Delete safety: private; deletion bypasses durable terminal cleanup and run history ownership.
- Smallest custom seam: `update_agent_run(id: String!, input: AgentRunUpdateInput!): AgentRuns!`, whose input carries three exclusive patches, `conversationTitle: String`, `end: Boolean` and `acknowledgeOutsideActivity: Boolean`. Exactly one must be sent; each preserves `omitted | null | value`, and null is `invalid_input` for all three.
- SeaORM transaction/domain module used: terminal instant-run ticket title update uses a SeaORM transaction, eligibility join, and an ActiveModel with only the changed title set.
- Protected fields excluded: identity, issue ownership, provider/session identity, scope, status, lifecycle, timestamps, prompts, launch configuration and filesystem fields.
- Identity/scope binding: required exact run ID; live instant AgentRun and private instant launch material must agree on issue identity, with nonempty persisted project and module identities and no document scope. No provider or runtime availability dependency.
- Drift/regression test: `instant_conversation_title_graphql` checks the three-field input allowlist, exclusivity, protected writes, blank rejection, unrelated scopes, durable reopen and unchanged lifecycle/session identity. Runs schema tests prove additive nullable migration preserves existing rows.
- Registry entry, if this is genuinely non-CRUD: none; this is restricted AgentRun model CRUD, recorded in the terminal aggregate custom mutation audit.

### Patch: `end` (chat runs only)

- Exact missing behavior: a person ends a chat run while the chat host may be down. The end must stand immediately and the T3 turn must still be stopped later.
- Why generated update is insufficient: an end is a Terminated terminal fact (status, ended_at, lifecycle, merge-turn release, the `agent_run.terminal` status event and the end-of-life origin) plus a `t3_cleanup_journal` row, in one transaction. A generated field write would set none of that and could leave an end with no cleanup.
- Shape: `end: true` only; `false` or `null` is `invalid_input`; exclusive with the other two fields. Allowed only when `host = 't3_thread'`. A terminal run is refused with `agent_run_end_unsupported`, which names `terminal_session_update`, the existing terminal seam.
- SeaORM transaction/domain module used: `end.rs` applies `ticketry_runs` `apply_terminal_fact_in_attributed` (Terminated, `PersonStopAction`) and `record_chat_cleanup_in` in one transaction, commits, then wakes the status stream. An already-ended run is returned unchanged; a second end keeps one journal row.
- No T3 call is made in the request. The chat host's recovery drains the pending cleanup row on every Ready transition and every periodic tick (interrupt, confirm idle, mark done).
- Protected fields excluded: the caller cannot choose the outcome, time, origin or exit code.
- Test: `instant_run_ticket::end` (host down ⇒ ended plus pending cleanup; idempotent; terminal refused) and `instant_conversation_title_graphql`.

### Patch: `acknowledgeOutsideActivity` (chat runs only)

- Exact missing behavior: a person marks activity seen that happened in T3 after the chat ended.
- Why generated update is insufficient: `t3_outside_activity_at` is never caller-writable (it is `seaography(ignore)`); the only write a caller may make is to clear it, and only on a chat run.
- Shape: `acknowledgeOutsideActivity: true` only; `false` or `null` is `invalid_input`; exclusive. A terminal run is refused with `agent_run_outside_activity_unsupported`.
- SeaORM transaction/domain module used: `outside_activity.rs`, one ActiveModel update setting only `t3_outside_activity_at` to NULL; an unmarked run is returned unchanged. The watcher's cursor (`t3_watch_ordinal`, `t3_watch_sequence`) is untouched, so the same T3 turn never marks the chat again.
- No status event: the caller refreshes its ticket list.
- Test: `instant_run_ticket::outside_activity` and `instant_conversation_title_graphql`.
