# CDN-3623: the hive direction (2026-12-10)

Recorded after the Tickets-stage draft (`tickets.md`, 37 tickets, not created). The person widened the goal and answered a round of follow-ups. **`spec.md` and `tickets.md` were revised to match this file on 2026-12-10**, on the person's word (H12). The drafts before the revision are kept as `spec.2026-12-09.before-hive.md` and `tickets.2026-12-09.before-hive.md`. The revision added four tickets (38 to 41) and still created none on the board. Where the spec had to decide something the person has not answered, it is listed as an unconfirmed spec decision (8 to 14) in the spec's Further Notes.

## The goal, in the person's words

> the scope of this project is now an executor across devices regardless of weather it is code execution or tasks. It becomes a library that manages the agent runs. It becomes an agent orchestrator with a backlog.

> this needs to become the executing harness for the whole needs of a software company such that they can run the tasks on any number of computers that they have set-up from anywhere.

Work is a workflow: an input, steps in a directed and possibly cyclic graph, then close, report that it is done and produce the work. Instant questions and small tasks stay supported.

> we should be able to support both, eventually. There may be one person with a few laptops or there can be a company where this runs on a mac mini that many people have access to.

> The best way to do this is to make the shape of this software fit the shape of a hive mind of people. It is not a heirarchical organization with centeralized decision making with access controls. The shape of this software should inspire people to pick up any task and work on them, collaborate with other people already working on things etc.

The person corrected an earlier reading: this is not mainly a queue ("you are reading too much into the queue idea").

## Decisions

| # | Decision | The person's words |
| --- | --- | --- |
| H1 | No scheduler assigns work and there are no permissions. People and machines pick work up. | see above |
| H2 | Every person's Ticketry joins the board as a peer, on a shared Mac mini too. Nobody opens another machine's Ticketry as a client. | "join as a peer." |
| H3 | Who may join a board, and whose provider sign-in runs an agent on a shared machine, are governed by the T3 Code link. Ticketry adds no accounts. | "This would also be goverend by the t3 link." |
| H4 | The full-access link that sync needs is accepted between colleagues for now. | "We just drive this through t3 code for now. If it is connected there, we just use that." |
| H5 | Each machine has its own switch, "Accept launches from other machines". It stays on that machine and does not sync. A machine with it off is not offered in the launch menu, and a request to it is refused with a reason. | "we might have to be able to gate these where it accepts external requests or not." / "Agreed!" |
| H6 | A ticket can have several live chats at once, and they are real chats, not side chats. ADR 0013 (one live agent per work item) is reversed. | "we should be able to have multiple chats per ticket." / "Yeah, it needs to be done." / "Not side chats, real chats." |
| H7 | Moving the Story to done ends its chats. | "Except if the story moves to done." |
| H8 | Two peers that pick up the same ticket while apart is accepted. No claim or lock machinery. | "I think that is okay, we will have emergant problems, but, thanks to agents, this is not really going to be a big deal." |

## What this changes in the grill decisions on the ticket

- **Decision 3** (own devices only, no accounts or permissions): "no permissions" stands. "Own devices only" does not.
- **Decisions 7 and 10** (preferences and "where you were" sync board-wide, last Mac wins): with several people these must belong to a person. Not yet decided by the person; raised by the agent.
- **Decisions 18 to 20** (transport is the T3 Code link): stand, and now also decide membership (H3).
- **Decision 26** (an agent uses the sign-ins of the Mac it runs on): stands, on a shared machine too (H3).
- **ADR 0013 and spec ticket 34** ("One live agent holds across Macs"): reversed by H6.

## Gaps the agent found (not decided)

- `spec.md` has no notion of a person. Changes are stamped with the Mac only. History and "who is on this" need a name. A name is identity, not a permission.
- A launch requires the module's local folder today (`module_folder_unusable`), so a task with no code has nowhere to run. Nothing models a ticket's finished output (checked by entity file names only).
- Whether a T3 Code link can join two different people's T3 Code was read in source (a link is made with a pairing code and no account) and never run.

## Second round (2026-12-10, answered in the question dialog)

| # | Decision | Answer chosen |
| --- | --- | --- |
| H9 | A state move that starts a new agent ends or continues only the chat that the previous state started. Chats that people started stay live. | "Only the state's own chat" |
| H10 | Several chats on one ticket on the same machine share the ticket's one worktree and branch. | "One shared worktree" |
| H11 | Every closed state (done, cancelled and any other state in a closed group) ends all live chats on the ticket. | "Every closed state" |
| H12 | The plan is revised to this direction. | "Revise the plan to be aware of this and make changes to that plan that contradict this direction." |

## Third round (2026-12-10, answered in the question dialog)

| # | Decision | Answer chosen |
| --- | --- | --- |
| H13 | Each ticket has one workflow chat: the first chat started with the state's prompt, whether by Run item, auto-start or a move. State moves end or continue only that one. Every further chat a person starts stays until a closed state. | "One workflow chat" |
| H14 | Starting a chat never ends another one. Run now on a ticket with a live chat adds a chat beside it. A chat is ended only by its End button, a state move (the workflow chat) or a closed state. | "Add a chat" |

Fact behind H13: today the incumbent of a state move is every live run of the work item (`execution/run_ending.rs`, `end_live_runs`), and `agent_runs` has no column that says what started a run.

## Still open

- Preferences and "where you were" belonging to a person: raised by the agent, written into the revised plan as an unconfirmed decision.
- Tasks with no code, and a ticket's finished output: not designed.
