# A chat-hosted run lets T3 drive Codex through T3's own app-server

A ticket run, or a Conversation, whose host is Chat (`t3_thread`) runs in a T3
thread. T3 starts its own `codex app-server` (or Claude) for that thread and
starts, resumes and interrupts its turns. Ticketry does not talk to that
app-server: it sends T3 orchestration commands (`thread.create`,
`message.dispatch`, interrupts) and reads T3's thread state.

ADR 0012 still holds for Ticketry's own resident app-server. That connection
reads and renames thread titles only and never sends `thread/start`,
`thread/resume` or `thread/fork`, so a terminal-hosted Codex CLI keeps control
of its conversation. The two do not meet: a terminal run's thread belongs to
its CLI, a chat run's thread belongs to T3.

A Codex Conversation launch asks T3 to title the thread (`generateTitle`), as
T3's own clients do for a new thread. T3 makes the title from the first message
with the model its settings name for short texts. Ticketry shows that title
until a person names the conversation, and shows no title it launched with.

Which host a ticket run uses is decided in Rust when the run is delivered: a
person's choice ("Run in terminal") wins; with no chat host installed the run
is Terminal; otherwise the stored default (`default_host`) applies, and an
unreadable value reads Terminal. A Chat run the host cannot take is refused
`chat_host_unavailable` and never falls back to a terminal silently. A Graph
Run resolves its host once, when the campaign is created, and every child it
launches uses that host.

## Considered options

- Driving chat runs through Ticketry's resident app-server was rejected: that
  connection must never take a thread away from its CLI (ADR 0012), and T3
  already owns turn control, approvals and the thread UI.
- Falling back to a terminal when the chat host is down was rejected: the
  person chose Chat, and a silent fallback hides that the host is not running.

## Consequences

- T3's Codex sessions add one `trust_level` entry per ticket worktree to the
  user's `~/.codex/config.toml`. Ticketry leaves them in place and does not
  prune them.
- T3-hosted agents load the user's own `~/.claude` and `~/.codex`, including a
  global `ticketry` MCP server with cross-project authority. This is an
  accepted risk: Ticketry builds no separate credential, sandbox or provider
  home for chat runs. Each run's own server is named `ticketry-r<n>`, and its
  first message says which server is the run's.
- With no chat host running, a live chat run cannot be stopped by
  replacement. A Workflow start that would replace a live Workflow chat is
  refused `chat_host_unavailable` until a person ends that chat, which needs
  no host. A start that itself needs the chat host is refused the same way.
  A person's start on the terminal beside it proceeds as an Added chat
  (ADR 0016).
