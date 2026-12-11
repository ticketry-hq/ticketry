# Several chats on one ticket

Supersedes [ADR 0013](0013-one-live-agent-per-work-item-decided-by-the-edge.md).

A ticket can have several live task runs across the terminal and chat hosts.
They use the ticket's working checkout and branch. Each run is permanently
either a Workflow chat or an Added chat. The launch preparation transaction
assigns the role. A state move, auto-start, automation retry, or Graph Run
creates a Workflow chat. A person starting a run through Run item, Run now,
the launch menu, or MCP creates a Workflow chat when there is no live
Workflow chat and an Added chat otherwise. Starting one leaves all other runs
alone. The migration treats existing task runs as Workflow chats, preserving
the behavior of existing Workflow sessions and pending cleanup. If a stage
pipeline or Workflow chat already holds the ticket, a person-started run
starts independently of that pipeline.

The pipeline keeps that ownership between agent steps, including while a
check runs or it is held. A person's independent launch remains an Added chat
during that gap. The pipeline's own kickoff remains the Workflow chat,
identified by its persisted decision or request identity.

A transition that delivers a destination run uses the edge's existing
handoff setting. A handoff continues the Workflow chat in its own session
when that session can accept delivery in the destination checkout. A fresh
destination ends previous Workflow chats and waits for confirmed cleanup.
Added chats are unaffected, including when a person takes a replacing edge
with an automatic destination launch. Graph Run scheduling and retries use
Workflow chat liveness and the existing cleanup checks on the claimed run.

A terminal end requires a verified kill. A chat end records an end and
requires the host to confirm that its thread and child threads are idle and
that the run server is removed. With no chat host, an ended run counts as
ended and a live Workflow chat refuses a replacement with
`chat_host_unavailable`. Unconfirmed chat cleanup keeps
`previous_run_unconfirmed`, and failed terminal cleanup keeps
`previous_agent_not_ended`. These failures commit the state and settle the
destination's prepared launch and Automation Attempt without starting a
replacement. Recovery respects the settlement and never starts a launch
whose replacement decision is still undelivered.

Moving into a completed or cancelled state commits independently of host
availability and ends every live task-scope run, including Workflow and Added
runs. Task shells keep running. The ordinary host cleanup
mechanisms finish the stops, including chat cleanup deferred until its host
returns. End and `terminate_current_run` remain bound to one run.
Starting new work on a ticket already in a closed state is refused with
`ticket_closed`; this prevents starting a run that closed-ticket reconciliation
would immediately end.

The ending agent is responsible for any `<source-state>-handoff.md` note
requested by its launch prompt. Ticketry includes the note in a replacement
prompt when it exists.

## What changed from ADR 0013

- The one-live-agent limit and Run now replacement are removed. A person's
  start adds a run.
- The transition edge, host-specific confirmed cleanup, failure settlement,
  and handoff-note rules remain, scoped to the Workflow chat.
- `chat_host_unavailable` blocks a Workflow replacement that needs that host.
  It does not prevent an independent user start beside that chat.
- Manual moves no longer skip a destination's automatic launch merely because
  a run is live (`live_agent_present`). Its edge acts on Workflow only.
- Worktree discard still checks every live run using that checkout, including
  Added chats; narrowing graph scheduling to Workflow chats does not weaken it.
