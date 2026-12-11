# One live agent per work item, decided by the transition edge

Superseded by [ADR 0016](0016-several-chats-on-one-ticket.md).

A work item has at most one live task agent. The transition edge's existing
handoff mark is the only thing that decides what happens to that agent on an
agent move or Run Now: a handoff edge continues the agent in its own session,
a replacing edge ends it on its host and waits for confirmed cleanup before
the destination starts fresh, whichever host either agent runs on. A terminal
agent's cleanup is a verified kill; a chat agent's is its end recorded, no
active T3 run on its thread or its child threads, and its run server removed.
If the cleanup is not confirmed, the state still commits, nothing starts, and
the launch-failure indicator offers retry (`previous_agent_not_ended`, or
`previous_run_unconfirmed` for a chat agent). With no chat host installed
(the chat gate closed, no or invalid chat host configuration, or a build that
is not macOS) nothing can confirm a chat agent's cleanup, so Ticketry's own
record decides: a chat agent recorded as ended counts as ended, and a live
one is never ended by replacement. Every start on its work item, Graph Run
retries and serial frontiers included, is refused alike with
`chat_host_unavailable` until a person ends that agent, which needs no host.
The destination's prepared launch is settled failed with the refusal, and
terminal recovery never starts a launch whose decision is still ending the
previous agent. Manual moves in Studio never end or start an agent while one
is live.

Handoff notes — the document an ending agent leaves for its replacement, named
`<source-state>-handoff.md` in the task's design directory — are the agent's
job under the state's launch prompt. Ticketry does not type a request for
them, wait for them, or block a move on them. It only names the note in the
replacement's launch prompt when the file exists.

## Considered options

- Letting agents stack on one work item was rejected: no current use needs two
  agents on one story, and stacking is what made replacing moves ambiguous.
- A second per-edge flag separating "keep agent" from "deliver prompt" was
  rejected: keep-without-prompt has no use, and one mark is easier to read.
- System-orchestrated notes (Ticketry types `/handoff`, waits up to a timeout,
  rejects the move or holds it pending until the file lands) were designed and
  then rejected: they add a pending-transition state, a timeout, path watching,
  a per-provider skill dependency, and a deadlock when the moving agent is
  inside the tool call. A prompt instruction achieves the same with no
  machinery.
- Run Now previously refused while another run was live on the work item; it
  now replaces that run, because a person pressing Run Now has already decided
  which agent should be working.
