## AgentRun / update_agent_run

- Generated capability attempted: Seaography rc.9 AgentRuns generated update and the selective generated mutation helper.
- Exact missing behavior: a required concrete run identity, title trimming and blank rejection, and eligibility checked against the existing private instant launch material and AgentRun scope before a title-only write.
- Why `.graphql` selection/alias/adapter is insufficient: callers cannot enforce protected-field absence or persisted eligibility.
- Why `ColumnOptions`, skips, guards, or `entity_filter` are insufficient: skips can allowlist the title and a filter can scope rows, but the generated update retains optional filters and bulk semantics. It cannot bind a required single identity.
- Why a database constraint/default and SeaORM lifecycle hooks are insufficient: generated update bypasses before-save hooks; a simple column constraint cannot bind the concrete identity or check private launch material eligibility.
- Create-one safety: private; arbitrary creation would bypass launch preparation and lifecycle ownership.
- Create-batch safety: private for the same reason, compounded across runs.
- Update safety: generated update remains private; only the restricted run patch input is public.
- Delete safety: private; deletion bypasses durable terminal cleanup and run history ownership.
- Smallest custom seam: `update_agent_run(id: String!, input: AgentRunUpdateInput!): AgentRuns!`, whose input carries five exclusive patches, `conversationTitle: String`, `end: Boolean`, `acknowledgeOutsideActivity: Boolean`, `close: Boolean` and `reopen: Boolean`. Exactly one must be sent; each preserves `omitted | null | value`, and null is `invalid_input` for all five.
- SeaORM transaction/domain module used: terminal instant-run ticket title update uses a SeaORM transaction, eligibility join, and an ActiveModel with only the changed title set.
- Protected fields excluded: identity, issue ownership, provider/session identity, scope, status, lifecycle, timestamps, prompts, launch configuration and filesystem fields.
- Identity/scope binding: required exact run ID; live instant AgentRun and private instant launch material must agree on issue identity, with nonempty persisted project and module identities and no document scope. No provider or runtime availability dependency.
- Drift/regression test: `instant_conversation_title_graphql` checks the five-field input allowlist, exclusivity, protected writes, blank rejection, unrelated scopes, durable reopen and unchanged lifecycle/session identity. Runs schema tests prove additive nullable migration preserves existing rows.
- Registry entry, if this is genuinely non-CRUD: none; this is restricted AgentRun model CRUD, recorded in the terminal aggregate custom mutation audit.

### Patch: `end` (chat runs only)

- Exact missing behavior: a person ends a chat run while the chat host may be down. The end must stand immediately and the T3 turn must still be stopped later.
- Why generated update is insufficient: an end is a Terminated terminal fact (status, ended_at, lifecycle, merge-turn release, the `agent_run.terminal` status event and the end-of-life origin) plus a `t3_cleanup_journal` row, in one transaction. A generated field write would set none of that and could leave an end with no cleanup.
- Shape: `end: true` only; `false` or `null` is `invalid_input`; exclusive with the other four fields. Allowed only when `host = 't3_thread'`. A terminal run is refused with `agent_run_end_unsupported`, which names `terminal_session_update`, the existing terminal seam.
- SeaORM transaction/domain module used: `end.rs` applies `ticketry_runs` `apply_terminal_fact_in_attributed` (Terminated, `PersonStopAction`) and `record_chat_cleanup_in` in one transaction, commits, then wakes the status stream. An already-ended run is returned unchanged; a second end keeps one journal row.
- No T3 call is made in the request. The chat host's recovery drains the pending cleanup row on every Ready transition and every periodic tick (interrupt, confirm idle, mark done).
- Protected fields excluded: the caller cannot choose the outcome, time, origin or exit code.
- Test: `instant_run_ticket::end` (host down ⇒ ended plus pending cleanup; idempotent; terminal refused) and `instant_conversation_title_graphql`.

### Patch: `acknowledgeOutsideActivity` (chat runs only)

- Exact missing behavior: a person marks activity seen that happened in T3 after the chat ended.
- Why generated update is insufficient: `t3_outside_activity_at` is readable on the scoped AgentRuns query and excluded from update inputs. A caller can only clear it through the acknowledge patch on a chat run.
- Shape: `acknowledgeOutsideActivity: true` only; `false` or `null` is `invalid_input`; exclusive. A terminal run is refused with `agent_run_outside_activity_unsupported`.
- SeaORM transaction/domain module used: `outside_activity.rs`, one ActiveModel update setting only `t3_outside_activity_at` to NULL; an unmarked run is returned unchanged. The watcher's cursor (`t3_watch_ordinal`, `t3_watch_sequence`) is untouched, so the same T3 turn never marks the chat again.
- No status event: the caller refreshes its ticket list.
- Test: `instant_run_ticket::outside_activity` and `instant_conversation_title_graphql`.

### Patch: `close` (chat runs only)

- Exact missing behavior: a person closes a chat for good from its tab. A live chat must end as End ends it, and the chat must leave the Conversations rows and the ticket's Chat tab, yet still count as ended today and come back if T3 sees a new turn on it.
- Why generated update is insufficient: closing a live chat writes End's terminal fact and cleanup journal, the close metadata, and settlement debt for its T3 thread in one transaction. The generated AgentRuns output exposes `closed_at`, `closed_by` and `reopened_at`. Existing restricted inputs allow the caller to request a close using only `close: true`.
- Shape: `close: true` only; `false` or `null` is `invalid_input`; exclusive with the other four fields. Allowed only when `host = 't3_thread'`; a terminal run is refused with `agent_run_end_unsupported`, as End is, naming `terminal_session_update`.
- SeaORM transaction/domain module used: `close.rs` calls `ticketry_runs::close_chat_run`, which in one transaction applies the same terminal fact and cleanup as End (`end_live_in`, shared with `end_chat_run`) when the run is live, then sets `closed_at` and appends an `agent_run.terminal_activity` frame (`type: "closed"`) carrying the run's holding read after the mark, so every watcher learns `closed_at` and the frame follows the end's own; it commits, then wakes the status stream. A closed run is returned unchanged; an ended one is only marked.
- Reopening: the watcher's outside-activity write clears `closed_at` with the mark it sets when the turn was requested after the close (`ticketry-chat-host` `outside_activity.rs`), so a closed chat with a new T3 turn is listed again; a turn from before the close, seen by a later poll, marks the chat and leaves it closed.
- Reads: `instant_run_tickets` lists closed chats in their own part after the ended ones, most recently ended first and bounded at 20 like that part, all parts read in one transaction, with `closed_at` set; the page hides them as rows but counts them as ended today.
- Protected fields excluded: the caller cannot choose the outcome, time, origin, exit code, close time, close author, reopen time, T3 thread identity or outside activity timestamp.
- Test: `instant_run_ticket::close` (`close_tests.rs`: live chat ends and closes, ended chat is only marked, both closes stream their mark after the end, a second close is unchanged, a reopened chat closes again, terminal refused, unknown run not found), `instant_conversation_title_graphql` (exclusivity, terminal refusal), `instant_run_ticket_graphql` (closed part and its bound) and the chat host's `watcher_reopen_tests.rs`.

### Patch `reopen` for chat runs

- The existing `update_agent_run` mutation accepts `reopen: true` as its fifth exclusive patch. The T3 host must confirm the unsettle before Ticketry clears the close. The caller cannot write `closed_at`, `closed_by` or `reopened_at` directly.
- Generated update cannot order host acknowledgement and readback against this run's settle drain or atomically compare the close generation, update the run, remove the journal, and publish its holding.
- The restricted resolver binds the run identity, refuses terminal runs, and returns an open chat without querying the host slot. A closed run delegates via the existing `RunHosts.chat` slot to `RunHost::reopen`. The transaction uses the shared Runs reopen write and preserves the recorded end and lifecycle.
- `instant_conversation_title_graphql` covers the five-field input, terminal refusal, unavailable host and open-chat no-op. The chat host's `chat_reopen_tests.rs` covers T3 refusal, confirmed and ambiguous replies, storage rollback and serialization with the close drain.
