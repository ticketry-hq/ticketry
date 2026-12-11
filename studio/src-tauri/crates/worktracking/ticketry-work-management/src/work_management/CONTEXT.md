# Work Management

Owns workspaces, projects, work items, types, workflows, launch bindings, and
the durable planning database.

## Language

**Shared board**:
The same board held on several Macs that exchange its changes.

**Board Mac**:
One Ticketry installation participating in a Shared board with a stable identity.

**Sync link**:
A connection between two Board Macs that carries their board changes.

**Number reserve**:
The ticket numbers a Board Mac owns and can assign locally. A Mac uses its
ordinary numbers first and can issue from its disjoint overflow progression
during a partition or while it waits for another grant.

Number authority is private to Work Management. The allocator uses SQLite
statements to reserve disjoint ranges, advance cursors, and record indivisible
grants within the existing immediate command transaction. Generated WorkItem
CRUD continues to read the ticket number and the restricted create assigns it.
The private allocation records have no independent CRUD surface. The
`board_number_reserve` integration test verifies the public mutation and exact
readback through a partition and across replication.


**Launch binding**:
The per-(issue type, workflow state) policy that governs how an agent is
launched when a work item of that type sits in or enters that state: prompt,
required skills, Stage skills, model, reasoning, auto-start.

**Required skills**:
Skills the runtime must have available before it may launch the stage. They are
an availability guard. They do not populate or restrict Stage skills.

**Stage skills**:
The ordered, free-form skill names a user selects for a workflow stage.
Ticketry adds them to the composed task prompt for fresh launches and handoffs.
It does not submit a separate skill command. An empty list adds no Stage skills
section.

**Handoff**:
A per-workflow-edge flag configured beside the edge's origin permission. When
the destination has auto-start enabled, a handoff sends its composed prompt,
including Stage skills, once to the work item's live agent session. Without a
live, input-capable session, Ticketry starts a fresh run. With auto-start off,
the move sends no prompt and starts no run.
_Avoid_: resume-on-transition, carry-over, handoff mode

**Delivery mode**:
How a destination reached its agent: `continued` (typed into the work item's
live session across a handoff edge) or `started_fresh` (a new run spawned).
Recorded on the Automation Attempt and published on the status feed. A handoff
edge with no live, input-capable session falls back to `started_fresh`.
_Avoid_: handoff result, resumed

**Transition origin**:
Who moved the work item between states: `human` or `agent`. Enforced against
the workflow edge only; launch behavior after a committed transition is
origin-blind.
