# Ticketry Context Map

## Contexts

- **[Work Management](./studio/src-tauri/crates/worktracking/ticketry-work-management/src/work_management/CONTEXT.md)** owns workspaces, projects, work items, types, workflows,
  launch bindings, and the durable planning database.
- **Agent Execution** owns dependency-graph runs, launch readiness, retry
  attempts, and durable agent-run lifecycle.
- **[Workspace Runtime](./studio/src-tauri/crates/execution/ticketry-workspace-runtime/src/worktree/CONTEXT.md)** owns
  tmux-backed terminal sessions, document access, and task worktrees.
- **Studio Experience** owns the human-facing workspace, navigation, local view
  projections, editing interactions, and desktop API client.
- **[Desktop Runtime](./studio/src-tauri/crates/app/ticketry-desktop/src/desktop/CONTEXT.md)** owns the
  Tauri/webview boundary, in-process Rust tasks, native terminal renderer, and
  application lifecycle.
- **Phone App** (`studio/phone.html`, `studio/src/phone`,
  `studio/src-tauri/crates/app/ticketry-phone`) owns the phone's screens and its
  sign-in to one Mac. It keeps no board of its own.
- **Phone Link** (`studio/src-tauri/crates/surfaces/ticketry-phone-link`) owns the
  loopback entrance on the Mac, off by default on port 45210, and which phones
  are paired with it.

## Relationships

| Upstream | Relationship | Downstream |
| --- | --- | --- |
| Studio Experience | reads and mutates work through owned GraphQL operations | Work Management |
| Agent Execution | reads dependency and launch policy; writes execution outcomes | Work Management |
| Agent Execution | creates and observes agent sessions | Workspace Runtime |
| Studio Experience | opens terminals, documents, and worktrees through GraphQL or narrow native commands | Workspace Runtime |
| Desktop Runtime | loads the Studio webview and owns Rust service tasks | Studio Experience |
| Desktop Runtime | embeds the native terminal renderer while tmux retains durable sessions | Workspace Runtime |
| Desktop Runtime | hosts the phone link and pairs phones from Settings | Phone Link |
| Phone App | pairs once, then reads and changes the paired Mac's board and directs its chat runs | Phone Link |
| Phone Link | passes GraphQL through and starts, reads and answers chat runs | Work Management, Agent Execution |

## Translation risks

- Backend work items are authoritative, but Studio keeps several projections:
  backlog/task collections and separate issue-detail records.
- The durable status feed publishes Work Item revisions and deletions, workflow
  catalog changes, and execution facts. Studio uses each fact to refresh its
  affected projections. An applied board change publishes the same fact with a
  fresh local revision. The board change log serves peer catch-up and retains
  its own cursors.
- Terminal lifecycle state, native viewer state, and tmux liveness are separate
  axes and must not be collapsed into one status.
