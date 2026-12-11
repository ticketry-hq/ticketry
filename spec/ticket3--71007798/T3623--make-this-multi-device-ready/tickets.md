# CDN-3623: Make this multi-device ready — ticket breakdown

**Status: draft, 2026-12-09, revised 2026-12-10 to the hive direction. Nothing here has been created on the board.** The person asked for the tickets to be documented and not created yet. The Story is still in `Tickets`.

**What the 2026-12-10 revision changed.** The person's decisions H1 to H14 are in `hive-direction.md`, and `spec.md` is revised to them. The draft before the revision is kept as `tickets.2026-12-09.before-hive.md`.

- **Four tickets added, numbered 38 to 41** so that 1 to 37 keep their numbers. They are written at the end of this file; the overview shows where they fall. 38 and 39: several chats on one ticket. 40: people on a board. 41: a Mac accepts or refuses launches from other machines.
- **Tickets changed:** 1, 12, 15, 16, 18, 19, 23, 24, 30, 31, 33, 34, 36.
- **New edges:** 12 waits for 40. 18 and 19 wait for 40. 23 waits for 38 and 40. 31 and 33 wait for 41.
- **Tickets 38 and 39 need nothing from the rest** and can be built in parallel with step 1.

Source of truth for the design: `spec.md` in this directory. Story numbers below refer to its User Stories, and "spec decision N" to the numbered list under its Further Notes.

## How to read this

- 41 tickets. 1 to 37 are in dependency order; 38 to 41 follow them. Each is meant to fit one fresh agent session.
- **[seam]** proven in tests only, with nothing on screen. **[screen]** has UI and carries the interaction-design review. **[you]** needs the person at two Macs.
- "Blocked by" lists only tickets that genuinely gate the work. Numbers are this document's numbers until the tickets exist.
- Every ticket's parent is CDN-3623. Tickets carry no file paths, on purpose.
- Rules that hold for every ticket: no agent and no automated test touches the person's T3 Code, its data folder or its ports; T3 Code is never forked, patched, started, stopped or reconfigured; the built-in chat host gets none of this; nothing new is designed for terminal runs; no ticket is cut for the Board server (parked as CDN-3646).

## Open questions before these are created

The person has not answered these. My recommendation is first in each.

1. **Granularity.** 41 tickets as listed, or merge some (for example 5, 6 and 7, or 24 and 26), or split some (for example 3, 4, 12 or 29).
2. **Edges.** As listed. Two alternatives: Proof 1 blocks all of step 1, not only tickets 14, 15 and 24; or ticket 36 gets no blocker and "sharing turns the switch on" moves into ticket 16.
3. **How the two proofs are filed.** As Implementation tickets without the `ready-for-agent` tag, because an agent can only prepare the probe and the checklist and the person runs them. A PathFind ticket (as CDN-3615 was) is born in `Spec` with auto-start on, so an agent would start on each proof the moment it is created.
4. **The two-Mac checklist runs.** One ticket per delivery step for the person, each waiting for its step and blocking nothing (45 tickets in total). Alternatives: no extra tickets, or one per step that also gates the next step. Until this is answered, the tickets below only add their lines to the checklist.

Edges that differ from the list shown in the conversation. Each was added because an acceptance criterion needs what the added ticket delivers:

- Ticket 6 is also blocked by 8 (a ticket kept after a delete leaves a history line) and by 11 (a delete waits for every Mac's acknowledgement).
- Ticket 9 is blocked by 5 and 8, not 4 and 8 (a rule changed on the other board has to sync first).
- Ticket 19 is blocked by 4, not 3 (the place the person was has to exist on the other board).
- Ticket 20 is also blocked by 12 (a Mac that joins later receives files that already existed).
- Ticket 23 is also blocked by 11 ("last known" needs to know a Mac is unreachable).
- Ticket 33 is blocked by 24, 28 and CDN-3619 (the launched chat opens in its tab; 24 already waits for 14 and 23).

## Facts about the board, for whoever creates these

- An Implementation ticket is born in `Implement` with auto-start off. Creating one starts no agent.
- A PathFind ticket is born in `Spec` with auto-start on.
- The Story's move from `Tickets` to `Implement` is not allowed for an agent.
- Create in the order below, set each ticket's native `blocked_by` edges straight after creating it, then tag it `ready-for-agent` (except as question 3 decides).
- Edges outside this Story: CDN-3617 gates ticket 24, CDN-3619 gates ticket 33. Both are in `Implement` today.
- No tracker or label configuration exists under `docs/agents`. Running `/setup-matt-pocock-skills` would record it.

## Overview

| # | Title | Blocked by | Stories | Mark |
| --- | --- | --- | --- | --- |
| 1 | Proof 1: T3 Code carries a connection between two Ticketrys | none | 76, 77 | you |
| 2 | Two boards in one test | none | 79 | seam |
| 3 | First sync: a ticket edit on one board reaches the other | 2 | 12, 14, 22, 23, 24 | seam |
| 4 | The whole board syncs, and every table is classified | 3 | 12, 15, 20, 21, 78 | seam |
| 5 | Blockers, ticket labels and workflow transitions sync | 4 | 12, 15 | seam |
| 6 | Delete against edit | 4, 8, 11 | 25 | seam |
| 7 | Reorders made apart | 4 | 28 | seam |
| 8 | Ticket history in Details | 3 | 27 | screen |
| 9 | State moves made apart, automatic launch judged once | 5, 8 | 26, 29 | seam |
| 10 | Ticket numbers without the other Mac | 3 | 17, 18, 19, 19a | seam |
| 11 | Catching up and the version pause | 3 | 13, 43, 44 | seam |
| 12 | Share a board and join it | 4, 10, 40 | 5, 6, 7, 8, 81, 85 | seam |
| 13 | Leave a board, remove a lost Mac | 6, 12 | 9, 10 | seam |
| 14 | The sync link through T3 Code | 1, 3, 12 | 75 | seam |
| 15 | Settings: switch board sharing on and see your linked Macs | 1, 12 | 1, 2, 3, 4, 11, 80, 81 | screen |
| 16 | Settings: join, leave and remove | 13, 14, 15 | 5 to 10, 81 | screen |
| 17 | Footer notices when sync is not working | 11, 14, 15 | 40, 41, 43, 45 | screen |
| 18 | Preferences follow the person | 4, 40 | 16, 83 | seam |
| 19 | Open where I last was | 4, 40 | 31, 32, 33, 34, 83 | |
| 20 | Attachments on every Mac | 4, 12 | 36 | seam |
| 21 | Design-directory documents follow the ticket | 20 | 35, 37, 39 | |
| 22 | Document clashes, large files and git-tracked folders | 8, 21 | 38 | |
| 23 | Runs on other Macs are listed | 4, 11, 38, 40 | 30, 42, 48, 49, 82, 92, 94 | screen |
| 24 | A chat on another Mac, live and typeable in its tab | 1, 14, 23, CDN-3617 | 46, 47 | screen |
| 25 | The run badge follows a run on another Mac | 14, 23 | 51 | |
| 26 | A T3 Code version this Ticketry cannot show | 24 | 50 | screen |
| 27 | Proof 2: T3 Code's thread move when the code is already there | none | 63 (risk) | you |
| 28 | The board knows each Mac's worktrees and folders | 4 | enables 60, 62, 66 | seam |
| 29 | Move, the code part | 28 | 55, 56, 57, 58, 60, 62 | seam |
| 30 | Move, the conversation part | 24, 27, 29 | 63, 64 | seam |
| 31 | Move on screen: "Move here" and "Send to" | 30, 41 | 52, 53, 54, 59, 62 | screen |
| 32 | Clone or choose a folder when Move needs one | 31 | 61 | screen |
| 33 | Launch a run on another Mac | 24, 28, 41, CDN-3619 | 65, 66, 67, 87 | screen |
| 34 | State moves reach the workflow chat on another Mac | 33 | 68, 91 | |
| 35 | Clone a module's repository from the launch flow | 32, 33 | 69 | screen |
| 36 | Keep Ticketry running in the background | 15 | 70, 71, 73, 74 | screen |
| 37 | Start hidden at login | 36 | 72 | |
| 38 | Several chats on one ticket (alongside step 1) | none | 88, 89, 90, 91, 92, 93 | seam |
| 39 | Several chats on one ticket, on screen (alongside step 1) | 38 | 88, 94 | screen |
| 40 | People on a board (step 1) | 4, 8 | 27, 80, 82, 84 | seam |
| 41 | A Mac accepts or refuses launches from other machines (before step 3) | 11, 16 | 86 | screen |

Every user story from 1 to 94 and 19a appears in at least one row.

---

# Before step 1

## 1. Proof 1: T3 Code carries a connection between two Ticketrys [you]

### What to build

A small probe, and a written checklist the person runs on both of their Macs, that shows whether a program that is not T3 Code's own client can reach another Mac through the person's T3 Code link. Everything the spec says about T3 Code was read from source and never run; this ticket replaces that reading with a result. It also starts the two-Mac checklist that later steps add to.

### Acceptance criteria

- [ ] On the T3 Code versions installed on both Macs, the probe asks its own T3 Code for a client pairing to a linked environment, redeems it at the other Mac's T3 Code, and opens the preview tunnel to a loopback port there, as a long-lived two-way connection, in both directions.
- [ ] The written result records the T3 Code version on each Mac, and: whether redemption needs DPoP; whether the minted session carries the terminal permission the tunnel needs when Ticketry's own sign-in lacks it; whether the existing link (access "auto") qualifies or a full-access link is needed in each direction; how the connection behaves when idle under T3 Connect; how a listener can check with its own T3 Code that a dialler holds a valid session there; whether an embedded chat view on this Mac can sign in to the other Mac's T3 Code with such a credential and load a thread page from its address.
- [ ] The result records what happens when T3 Code is quit on one Mac while Ticketry keeps running.
- [ ] The result records whether a link between two different people's T3 Code behaves the same, in particular with different T3 Connect accounts or none. If the person has no second person's T3 Code to test with, the result says this was not run.
- [ ] The probe is developed against scratch or fake T3 Code servers only. The run against the person's T3 Code is done by the person, by hand.
- [ ] The two-Mac checklist exists, with Proof 1 as its first section.
- [ ] The result states plainly "passes" or "fails". On a pass it fixes the exact proof of origin that ticket 14 builds. On a fail, tickets 14, 15 and 24 stop and the private-network alternative is put to the person, with a note that it needs its own short specification.
- [ ] The result is saved in this Story's design directory and linked from the Story.

### Blocked by

None. Can start immediately.

---

# Step 1: board sync

## 2. Two boards in one test [seam]

### What to build

The new test seam every merge rule is checked on: two complete Ticketry backends inside one Rust test, joined by a plain two-way byte stream. Nothing runs two databases in one test today. This is a prefactor; it syncs nothing.

### Acceptance criteria

- [ ] One test starts two complete backends, each with its own temporary data directory and database, and neither sees the other's data.
- [ ] The test acts on each backend through public GraphQL and reads each backend's status feed.
- [ ] Each backend has one clock source, and the test sets it.
- [ ] The two backends can be joined by an in-memory byte stream that the test can cut and restore.
- [ ] A backend can be stopped and started again inside a test, keeping its data directory.
- [ ] Neither backend needs a window.
- [ ] The existing full-stack tests still pass.

### Blocked by

None. Can start immediately.

## 3. First sync: a ticket edit on one board reaches the other [seam]

### What to build

The tracer bullet for board sync. With two boards linked in the test seam, a ticket edited on one board appears on the other, and edits made apart merge by field. This ticket carries change capture, stamps, the change log, the applier and the announcement to Studio for one family of rows, so every later sync ticket only widens it. It also confirms, before anything else builds on it, that capture by generated database triggers holds (spec decision 1).

The two boards are paired by the test harness here. The person's way of joining arrives in ticket 12.

### Acceptance criteria

- [ ] A ticket field edited on one board has the same value on the other, read through public GraphQL.
- [ ] Different fields of one ticket edited on two boards while apart are both kept.
- [ ] The same field edited on two boards while apart ends with the later edit on both, without a prompt.
- [ ] An edit made after seeing the other board's edit wins even when that board's wall clock is behind. Equal stamps are settled by Board Mac identity.
- [ ] Capture is shown to hold on three points: every write path is captured, including writes that skip the write seam today; the clock the test sets reaches the stamp; a change applied from the other board is not captured again as a local change.
- [ ] If triggers fail any of the three, capture is built in the two write paths instead and the stray writes are brought onto them. The ticket records which was built and why.
- [ ] The change log is its own durable record, separate from the status feed's log, and survives a restart.
- [ ] Applying a received change is an internal model operation below the public write seam. The deviation is recorded with its evidence, and a test fails if anything but the sync applier uses it.
- [ ] An applied change appends the ordinary status-feed fact, so Studio refreshes through the path it has.
- [ ] Revisions stay local: an applied change takes a fresh local revision.
- [ ] Tests act only through public GraphQL and the status feed. None reads stamps, the change log or the applier.
- [ ] The new code sits below the app tier and does not depend on a window.
- [ ] The glossary gains Shared board, Board Mac and Sync link. The context map's statement about what the status feed publishes, and the Rust context file's process notes and sidecar glossary, are corrected.

### Blocked by

- 2

## 4. The whole board syncs, and every table is classified [seam]

### What to build

Widen the tracer to the board: every Mac shows the same projects, modules, tickets, states, issue types, labels, sprints, prompts and order. Every table and column is classified as synced, per Mac or mixed, and capture follows from that classification, so a new table cannot leak machine facts or be forgotten.

### Acceptance criteria

- [ ] Every table and every column has a classification, and a test fails on one that has none.
- [ ] Projects, modules, tickets, states, issue types, labels, module presentation order, sprints with their goals and suggestions, and prompts created or edited on one board are the same on the other.
- [ ] A per-Mac row, such as a Module folder, never appears on the other board.
- [ ] The per-Mac columns of a mixed row are not sent.
- [ ] A row hidden per window or per profile stays per Mac.
- [ ] The board for a module works on a Mac that has no Module folder for it.
- [ ] Both editions behave the same.

### Blocked by

- 3

## 5. Blockers, ticket labels and workflow transitions sync [seam]

### What to build

Rows identified today by a local number cannot be sent as they are, because the same number means different rows on two Macs. Give them a board-wide identity so that blockers, ticket labels, issue-type transitions, launch bindings and model reasoning links are the same on every Mac.

### Acceptance criteria

- [ ] Blockers, ticket labels, issue-type transitions, launch bindings and model reasoning links made on one board are the same on the other.
- [ ] Pure link rows are identified by their natural pair, and the rest by a new stable identifier. Local numbers are never sent.
- [ ] The same link made on both boards while apart ends as one link.
- [ ] Public GraphQL that addresses a row by its local number keeps working on each Mac.
- [ ] A blocker change applied from another Mac refreshes Studio; blockers gain the status-feed fact they lack today.

### Blocked by

- 4

## 6. Delete against edit [seam]

### What to build

A ticket deleted on one Mac and edited on the other is kept, so an edit is never thrown away with its ticket.

### Acceptance criteria

- [ ] A ticket deleted on one board and edited on the other, where the deleting board had not seen that edit, exists on both boards afterwards with the edit.
- [ ] The same holds when the unseen edit was to something beneath the ticket.
- [ ] A ticket deleted after its board had seen the edit is deleted on both.
- [ ] The outcome does not change when the two boards' clocks disagree.
- [ ] The kept ticket's history says it was deleted on one Mac and kept because of the other Mac's edit.
- [ ] A delete is remembered until every Board Mac has acknowledged it.

### Blocked by

- 4
- 8
- 11

## 7. Reorders made apart [seam]

### What to build

A list reordered on two Macs while apart ends in one order on both, never a scrambled mix.

### Acceptance criteria

- [ ] Tickets reordered on both boards while apart are in the same order on both afterwards.
- [ ] Two rows that end with an equal rank are ordered the same way on both boards.
- [ ] For lists whose order is rewritten as a whole (states, issue types, sprint goals), the later whole reorder wins on both boards.
- [ ] Readers tolerate equal positions.
- [ ] A rebalance on one board leaves both boards in the same order.

### Blocked by

- 4

## 8. Ticket history in Details [screen]

### What to build

Ticketry has no general ticket history today, only the record of state moves. Add a small synced history shown in the ticket's Details, so that every silent settlement leaves a line the person can read (spec decision 5).

### Acceptance criteria

- [ ] A ticket's Details shows its history.
- [ ] When the same field was edited on two Macs while apart, the history has one line saying what was settled, which value won and which Mac's value was replaced.
- [ ] No line is written when nothing was settled.
- [ ] State moves appear in the same history.
- [ ] The history is the same on every Mac.
- [ ] The screen has its state table (empty, loading, long, a Mac that has since been removed) and passes the interaction-design review.
- [ ] The ticket-details feature-map entry and its browser suite are updated.

### Blocked by

- 3

## 9. State moves made apart, automatic launch judged once [seam]

### What to build

A ticket moved to another state while the Macs were apart keeps that move, even if the other Mac's changes would have blocked it. The automatic launch a move can cause happens once, on the Mac where the person made the move.

### Acceptance criteria

- [ ] A state move made on one board while apart is kept on both, even when a rule changed on the other board would have refused it.
- [ ] When both boards moved the ticket while apart, the later move wins and both moves are in the history.
- [ ] A move records which Board Mac made it.
- [ ] One move causes exactly one automatic launch across the two boards, on the board where it was made.
- [ ] A move received from another Mac never starts an agent on this Mac.

### Blocked by

- 5
- 8

## 10. Ticket numbers without the other Mac [seam]

### What to build

A ticket's key is the same on every Mac and never changes, and a Mac can always give a new key at once without asking another Mac. Each Board Mac owns ranges of numbers, and a far band of its own for when a range runs out (spec decision 2). Creating a ticket is never refused.

### Acceptance criteria

- [ ] Tickets created on two boards while apart each get a key at once, and no two tickets share a key afterwards.
- [ ] A key never changes after it is given.
- [ ] A Number reserve is 200 numbers per project per Mac. A Mac that has used half asks any reachable Mac for more.
- [ ] One Mac holds the unassigned remainder of each project's ordinary numbers, and any Mac can receive it.
- [ ] A Mac that uses its whole reserve while no Mac is reachable continues in its own band above 100,000, and creating is not refused.
- [ ] No two Macs can hold the same band. A band covers every project, present and future, and cannot run out.
- [ ] A Mac returns to ordinary numbers as soon as it receives a new reserve.
- [ ] No path takes "highest number plus one" across a project. The counter rule holds per range and ignores keys in a band.
- [ ] A board that was never shared numbers exactly as today.
- [ ] The glossary gains Number reserve.

### Blocked by

- 3

## 11. Catching up and the version pause [seam]

### What to build

Each Mac keeps working alone while the other is off or unreachable, and catches up by itself afterwards. Two Macs on different Ticketry versions pause sync, so two versions never corrupt each other's data, and resume by themselves when they match.

### Acceptance criteria

- [ ] With the link cut, creating, editing, reordering, moving, archiving and deleting tickets all work on each board.
- [ ] When the link returns, both boards agree, with no restart.
- [ ] A board that was away longer than the status feed keeps its own log still catches up fully.
- [ ] Each Mac keeps what an absent Mac still needs, and no more than that once it has been acknowledged.
- [ ] Two boards sync only when their sync format version and their ordered set of applied migrations are equal.
- [ ] Otherwise sync pauses, each board keeps working alone, and the status names the Mac with the older Ticketry.
- [ ] Sync resumes by itself when the two match.
- [ ] Reachability and the pause are a per-Mac status of their own and never change Studio's service health.

### Blocked by

- 3

## 12. Share a board and join it [seam]

### What to build

The person's way of making a shared board. Switching sharing on, on a Mac that joins nobody, makes its board the shared board. Another Mac then joins it and takes a full copy. This ticket is the backend and its tests; the screens are tickets 15 and 16.

### Acceptance criteria

- [ ] Switching sharing on, on a Mac that joins nobody, gives it a Board Mac identity, starts stamping from that moment, and gives it every project's ordinary numbers and the first band. Nothing else changes on that Mac.
- [ ] A Mac can be joined only while sharing is on there.
- [ ] A join needs both Macs reachable, and is refused while the joining Mac has a live agent.
- [ ] Before anything is replaced, the joining Mac's whole database is copied to a backup file in its data directory, and the join returns that location.
- [ ] The joining Mac's synced data is replaced by the other board's. Its per-Mac rows that pointed at its old board are dropped and remain in the backup.
- [ ] After a join, Module folders are unset for the joined board's modules.
- [ ] The joining Mac receives a Number reserve and a band of its own.
- [ ] A third Mac joins the same way.
- [ ] Switching sharing on, and joining, take the Person this Mac belongs to: one already on the board, or a new name (ticket 40).
- [ ] A join needs no approval from any Person or Mac. The sync link's proof of origin is the only check on who joins (H3).
- [ ] Join is a named domain operation, recorded in the operation registry with its reason, and the registry still equals the live mutation surface.
- [ ] The Board Macs and their status are read through the generated GraphQL for the Board Mac model.
- [ ] Both editions behave the same.

### Blocked by

- 4
- 10
- 40

## 13. Leave a board, remove a lost Mac (CDN-3678) [seam]

### What to build

Leaving is safe: a Mac that switches sharing off keeps its copy of the board. A Mac that will not return can be removed from another Mac, so the remaining Macs stop waiting for it.

A lost Mac can have issued keys while disconnected that the remaining Macs have never seen. Retiring those allocations leaves gaps and preserves unique, immutable keys. A connected Leave can certify its unused ordinary numbers in an authenticated receipt.

### Acceptance criteria

- [ ] A Mac that leaves keeps its full copy and stops syncing. On connected Leave, one authenticated peer receives only the certified unused ordinary suffixes and any unassigned ordinary remainder the departing Mac owns. A lost reply can be retried with the same receipt and recipient.
- [ ] The detached copy uses its own ordinary high-water mark, with overflow available after ordinary exhaustion. The last active Mac on the shared board keeps creating while disconnected and after restart from its own ordinary authority or its own overflow band.
- [ ] Removing a lost Mac retires its still-owned ordinary ranges, any ordinary remainder, and its overflow band. Previously issued keys stay unchanged, and all other ownership is preserved.
- [ ] After a removal, no delete and no change waits for the removed Mac's acknowledgement.
- [ ] Leave and remove are named domain operations recorded in the operation registry.

### Blocked by

- 6
- 12

## 14. The sync link through T3 Code [seam]

### What to build

The real connection between two Board Macs: a listener on the listening Mac, a dialler that reaches it through the person's T3 Code link, and proof that the dialler came through that link. These are one ticket so that a listener never exists without its proof of origin. The earlier "no security work for now" answer does not cover this.

### Acceptance criteria

- [ ] A Board Mac opens one listener, bound to loopback only, on a port from a short fixed list that avoids T3 Code's. It exists only while sharing is on.
- [ ] The dialler asks its own T3 Code for a client pairing to the other Mac's environment, redeems it at the other Mac's T3 Code, and opens the preview tunnel to the other Ticketry's listener.
- [ ] Each pair of Macs keeps one sync link with keepalives, and either side may dial.
- [ ] Nothing is accepted before the dialler proves it holds a valid session on the listening Mac's T3 Code, checked by the listener with its own T3 Code, in the way Proof 1 fixed.
- [ ] At first join both sides store a pair key, and every later connection needs it from both sides.
- [ ] A connection from a program without the proof, or without the pair key, is refused and changes nothing.
- [ ] Ticketry contacts another Mac's T3 Code only at addresses its own T3 Code returned for a linked environment, and sends a credential only after that server reports the expected environment identity.
- [ ] Secrets are kept in private files in the data directory and are not reachable through GraphQL.
- [ ] The whole two-board suite also passes over two fake T3 Code servers, which gain client pairing, token redemption and the tunnel route.
- [ ] An opt-in live test links two scratch T3 Code servers on scratch ports with scratch data folders. It never runs by default. If T3 Code's command line cannot link two servers without a prompt, the test is dropped and the ticket says so.
- [ ] The link and its dialler are a new crate in the execution tier. The chat-host crate gains only the T3 Code calls it lacks.
- [ ] The ticket adds its lines to the two-Mac checklist.

### Blocked by

- 1
- 3
- 12

## 15. Settings: switch board sharing on and see your linked Macs [screen]

### What to build

The new board sharing section in Settings. The person switches sharing on for this Mac, sees the Macs already linked in their T3 Code by name, and is told exactly what is missing on each before a join can work. Ticketry reads T3 Code's state and never changes it.

### Acceptance criteria

- [ ] Sharing is a per-Mac switch, off by default. Nothing leaves a Mac while it is off.
- [ ] The section lists the Macs linked in the person's T3 Code by name. The person types no address and no code.
- [ ] For each Mac it says what is missing: My T3 Code mode, T3 Code's "Linked environments" setting, a qualifying link in each direction, the preview tunnel, the sign-in's permissions. Each message says what to do in T3 Code.
- [ ] A sign-in that lacks a permission is fixed by connecting again with a new pairing link, and the message says that.
- [ ] Ticketry changes none of T3 Code's settings or links.
- [ ] The Macs already on the board are marked as such in the list, each with its Person's name.
- [ ] Switching sharing on asks whose Mac this is: a name to type on the first Mac. There is no sign-in.
- [ ] Both editions show the same section.
- [ ] The screen has its state table (sharing off, on with no other Mac, not in My T3 Code mode, nothing linked, something missing, ready) and passes the interaction-design review.
- [ ] A new feature-map entry and browser suite for board sharing exist, the Settings entry is updated, and the drift check passes.
- [ ] The ticket adds its lines to the two-Mac checklist.

### Blocked by

- 1
- 12

## 16. Settings: join, leave and remove [screen]

### What to build

The screens for joining a board, leaving it and removing a lost Mac. A join replaces this Mac's own board, so the person is told before they confirm, and shown where the backup is.

### Acceptance criteria

- [ ] The person picks a Mac from the list and confirms a join. Before confirming they are told this Mac's own board will be replaced by the other Mac's board.
- [ ] The join asks whose Mac this is: a Person already on that board, or a new name.
- [ ] A join is refused with a plain reason while an agent is running on this Mac, or while the other Mac is unreachable or does not have sharing on.
- [ ] After a join the backup file's location is shown.
- [ ] After a join the person is asked to choose Module folders for the joined board's modules.
- [ ] Switching sharing off keeps this Mac's copy, and the screen says so.
- [ ] A Mac can be removed from any other Mac on the board, with a confirmation that says it will not sync again.
- [ ] Credentials and pairing stay behind desktop commands and never pass through GraphQL.
- [ ] The screens have their state tables and pass the interaction-design review.
- [ ] The board sharing feature-map entry and browser suite cover join, leave and remove.
- [ ] The ticket adds its lines to the two-Mac checklist.

### Blocked by

- 13
- 14
- 15

## 17. Footer notices when sync is not working [screen]

### What to build

The person sees nothing about sync while it works. When it does not, Studio's footer says what is wrong and what to do.

### Acceptance criteria

- [ ] Nothing about sync is shown while every Board Mac is reachable and in step.
- [ ] A notice names a Mac that is unreachable.
- [ ] A notice says sync is paused for version and names the Mac to update.
- [ ] A notice says the T3 Code link was removed or no longer qualifies, and what to do in T3 Code.
- [ ] Each notice clears by itself when its cause ends.
- [ ] Reachability is its own status and never becomes Studio's service health.
- [ ] The notice area has its state table and passes the interaction-design review.
- [ ] The feature-map entries for the shell layout and footer and for startup and service health are updated, and the browser suite covers each notice with the other Mac's state supplied at the network boundary.
- [ ] The ticket adds its lines to the two-Mac checklist.

### Blocked by

- 11
- 14
- 15

## 18. Preferences follow the person [seam]

### What to build

A person's keyboard shortcuts, default host and launch defaults are set once and are the same on every Mac of theirs. They never replace another person's (spec decision 9). The model list is the same for everyone on the board. Facts about a machine stay on that machine.

### Acceptance criteria

- [ ] A keyboard binding override and a launch default (including the default host) made on one board are the same on another board of the same Person.
- [ ] The same change is not applied on a board that belongs to another Person, and that Person's own values are untouched.
- [ ] A change to the provider and model catalogue made on one board is the same on every board.
- [ ] Provider activation syncs for the Person. Provider sign-ins stay per Mac.
- [ ] The global MCP setup choice stays per Mac.
- [ ] Studio on the other Mac shows the change without a restart.
- [ ] The glossary's Binding override entry says it belongs to the Person, not the host.

### Blocked by

- 4
- 40

## 19. Open where I last was

### What to build

Sitting down at another Mac of theirs, the person finds Ticketry open on the project, module, ticket and tab they last had open on any of their Macs. A new synced Resume point, one per Person, carries that. A window in the background is never moved (spec decision 3).

### Acceptance criteria

- [ ] The Resume point holds the open project, the open module, the selected ticket per module and each ticket's active tab. The open project is stored for the first time.
- [ ] Each Person has their own Resume point. The Mac of theirs they touched last sets it.
- [ ] A Mac adopts it when Ticketry starts, or when its window becomes active after another Mac of the same Person set a later one.
- [ ] A Mac never adopts another Person's Resume point.
- [ ] A window in the background does not change while the person uses another Mac.
- [ ] Layout such as pane sizes stays per Mac.
- [ ] A decision record amends the one-holding decision: navigation fields may be set from the person's own choice made on another Mac.
- [ ] The glossary gains Resume point.
- [ ] Covered on the two-board seam and in a browser suite.

### Blocked by

- 4
- 40

## 20. Attachments on every Mac [seam]

### What to build

A screenshot attached on one Mac opens on the other. This is the first use of file transfer over the sync link.

### Acceptance criteria

- [ ] A file attached to a ticket on one board can be opened on the other, with the same bytes.
- [ ] Files travel over the sync link by content digest. A file both Macs already hold is not sent again.
- [ ] An attachment added while apart arrives after the link returns.
- [ ] A Mac that joins later receives the attachments that already existed.
- [ ] Removing an attachment on one board removes it on the other.
- [ ] Where the bytes are kept stays a per-Mac fact.
- [ ] An attachment change applied from another Mac refreshes Studio; attachments gain the status-feed fact they lack today.

### Blocked by

- 4
- 12

## 21. Design-directory documents follow the ticket

### What to build

A ticket's specs and notes are on every Mac that has the Module folder, even though git ignores them. On a Mac with no Module folder they wait, and arrive when the person chooses a folder.

### Acceptance criteria

- [ ] A design-directory file written on one Mac appears on every Board Mac that has the Module folder.
- [ ] A Mac that joins later receives the documents that already existed.
- [ ] On a Mac without the Module folder the files wait, and are written out when a folder is chosen. Choosing the folder is all the person does.
- [ ] Documents of every ticket on the board are watched, not only those of tickets with a live run.
- [ ] A file written by sync reaches an open document through today's external-change behaviour, and a save still uses the Document revision digest.
- [ ] The document index stays the registry, and its root folder stays per Mac.
- [ ] A ticket's document tabs mean the same document on every Mac.
- [ ] The feature-map entry for descriptions and documents is updated.

### Blocked by

- 20

## 22. Document clashes, large files and git-tracked folders

### What to build

The edges of document sync, so that a silent settlement cannot destroy a document for good, a huge file cannot stall sync, and a folder git already carries is not carried twice (spec decision 4).

### Acceptance criteria

- [ ] A document changed on two Macs while apart ends with the later version, whole, on both.
- [ ] The ticket's history has a line naming the file.
- [ ] The replaced version is kept for thirty days and then removed. There is no screen for recovering it.
- [ ] A file over 50 MB is not synced, and the history line says so.
- [ ] Where a module's design directory is tracked by git and not ignored, sync sends only the files that git ignores or does not track there.

### Blocked by

- 8
- 21

## 23. Runs on other Macs are listed [screen]

### What to build

Each run says which Mac it is on. A run on another Mac is listed with that Mac and its last known status, and this Mac never acts on a run it does not own. This needs none of CDN-3617 to CDN-3620.

### Acceptance criteria

- [ ] A run started on one board appears on the other with its ticket, host kind, provider, model, Launch state, owning Mac, the Person who started it, whether it is the Workflow chat, and last known liveness.
- [ ] Working folder, terminal session and provider session are never sent.
- [ ] The ticket shows the run with its Person's and its Mac's name, and each chat tab from ticket 39 carries both. While that Mac is unreachable its status is marked as last known.
- [ ] A terminal run on another Mac shows its Mac and status and nothing else.
- [ ] Ending, recovery, reconciliation, cleanup, the chat watcher and the lost-run checks act only on runs this Mac owns. Restarting one backend while the other owns a live run leaves the run live on both.
- [ ] A ticket with live runs on two Macs shows them all, and a merge ends none.
- [ ] A person's start on a ticket whose Workflow chat is live on another Mac is an Added chat.
- [ ] A replacing or handoff move whose Workflow chat is on another Mac is refused, and the reason names that Mac (spec decision 7).
- [ ] A move into a closed state is never refused for a run on another Mac. Each board ends the runs it owns on the ticket when it makes or receives the move, including when it catches up after being away (spec decision 12).
- [ ] The run's presentation has its state table and passes the interaction-design review.
- [ ] The feature-map entries for ticket chat runs and for agent lifecycle and status are updated.

### Blocked by

- 4
- 11
- 38
- 40

---

# Step 2: live chats

## 24. A chat on another Mac, live and typeable in its tab [screen]

### What to build

A chat that runs on another Mac is shown in its tab on the ticket, live, and the person can type into it from this Mac. A ticket with several such chats shows each.

### Acceptance criteria

- [ ] The chat tab for a run on another Mac holds its own session on that Mac's T3 Code, obtained through the person's own T3 Code, and loads that server's chat page for the thread.
- [ ] The person can type into the chat from this Mac and the agent on the other Mac receives it.
- [ ] Each environment keeps its own web data store.
- [ ] A credential is sent only after the other server reports the expected environment identity, and only to an address the person's own T3 Code returned.
- [ ] When the other Mac is unreachable the tab says so and offers a way to try again.
- [ ] The built-in chat host is unchanged.
- [ ] Covered against two fake T3 Code servers and in the browser suite. The feature-map entries for agent chat and ticket chat runs are updated.
- [ ] The tab's states pass the interaction-design review.
- [ ] The ticket adds its lines to the two-Mac checklist.

### Blocked by

- 1
- 14
- 23
- CDN-3617

## 25. The run badge follows a run on another Mac

### What to build

The lifecycle badge in the Stories pane follows a run on another Mac while connected, so the pane is right on both Macs.

### Acceptance criteria

- [ ] Run liveness from another Mac is pushed over the sync link into the status feed's existing path, and stays one pushed value with one holding.
- [ ] The badge changes on this Mac within a few seconds of the run changing on the other.
- [ ] While the owning Mac is unreachable the last value is shown as last known.
- [ ] The feature-map entry for agent lifecycle and status is updated.

### Blocked by

- 14
- 23

## 26. A T3 Code version this Ticketry cannot show [screen]

### What to build

The other Mac's T3 Code updates by itself and can be a version this Ticketry cannot show. The tab then says so and offers to open the chat in T3 Code, so the person never sees a broken page.

### Acceptance criteria

- [ ] When the other Mac's T3 Code is a version this Ticketry does not support, the tab shows a plain message and no chat page.
- [ ] The tab offers "Open in T3 Code".
- [ ] The tab recovers by itself when the versions match again.
- [ ] The state passes the interaction-design review and is covered in the browser suite.
- [ ] The ticket adds its lines to the two-Mac checklist.

### Blocked by

- 24

---

# Before step 3

## 27. Proof 2: T3 Code's thread move when the code is already there [you]

### What to build

A written result, from the person's two Macs, of how T3 Code's own thread move behaves when the code is already on the destination. Move's conversation part is chosen from it.

### Acceptance criteria

- [ ] The result records whether the conversation can land in a worktree that already exists on the destination.
- [ ] It records what T3 Code does when its git bundle would be empty.
- [ ] It records whether a second acceptance is asked for on the destination.
- [ ] It names which of the three outcomes ticket 30 builds: the thread lands in the tracked worktree; T3 Code makes its own worktree and Ticketry adopts it; or neither works.
- [ ] If neither works, the fallback (a new chat run on the destination that points at the earlier chat) is put to the person before ticket 30 starts.
- [ ] The run against the person's T3 Code is done by the person, by hand.
- [ ] The result is saved in this Story's design directory and linked from the Story.

### Blocked by

None. Can start immediately.

---

# Step 3: Move

## 28. The board knows each Mac's worktrees and folders [seam]

### What to build

Before a Move or a launch on another Mac can be offered, each Mac must know what the others have. The board records, per Mac, which tickets have a worktree and whether a module has a folder and which remote it uses. Paths never leave their Mac.

### Acceptance criteria

- [ ] Each board shows, for every Board Mac, which tickets have a worktree, with its branch and head, and whether Ticketry made it or it was adopted from T3 Code.
- [ ] Each board shows, per module and Mac, whether a Module folder exists and the repository's remote address.
- [ ] No path is ever sent.
- [ ] The record follows a worktree being made, removed or moved to a new head, and a Module folder being chosen or cleared.
- [ ] The feature-map entries for worktrees and changes and for module folders and trust are updated.

### Blocked by

- 4

## 29. Move, the code part [seam]

### What to build

The half of Move that carries code, through the git remote only. It is ordered so that "stop, change nothing" is true: the destination reports first, and Move stops before changing anything when both Macs changed the ticket's worktree.

### Acceptance criteria

- [ ] The destination first reports its state for the ticket: Module folder present, worktree present, branch head, uncommitted changes.
- [ ] If the destination has uncommitted changes, or commits the source does not have, Move stops. Nothing has changed on either Mac, and the result says so.
- [ ] Otherwise the source makes a checkpoint commit on the ticket's own branch, with a clear "sync checkpoint" message, when there are uncommitted changes, and pushes the branch.
- [ ] The destination fetches and fast-forwards its worktree, or creates the worktree from the pushed branch when it has the Module folder and no worktree.
- [ ] Ignored files such as `.env` stay where they are.
- [ ] No code travels between the Macs directly.
- [ ] Move is refused with a plain reason when the module has no git remote, the source cannot push, or the other Mac is unreachable.
- [ ] A failure leaves the source as it was. The push and the fast-forward are safe to repeat.
- [ ] Fetch and fast-forward go through the one approved way Ticketry talks to git.
- [ ] Move is a named domain operation recorded in the operation registry.
- [ ] Tested with real temporary git repositories sharing one bare remote.
- [ ] The glossary gains Move, and says it is never called a handoff.

### Blocked by

- 28

## 30. Move, the conversation part [seam]

### What to build

Start a fresh destination chat after the Git transfer. The first message links to the readable original. The person approved this fallback after Proof 2 found that T3 Code starts a destination turn before Ticketry can attach the verified checkout and tools.

### Acceptance criteria

- [ ] Move carries one chat, the one it is used on. It is available only when no run on the ticket on the source Mac is in the middle of a turn, because they share one worktree.
- [ ] After code transfer, the destination verifies the checkout and attaches ticket tools before starting the fresh chat. Its first message links to the original.
- [ ] The source's run ends with the reason "moved", and the destination's run records which run it continues.
- [ ] The ticket shows the fresh destination chat and keeps the original history readable.
- [ ] The ticket's other runs stay where they are, and the destination's run keeps the moved run's Workflow or Added mark.
- [ ] A confirmed failure before the destination starts leaves the original chat running. A lost reply retries the same operation.
- [x] The person approved the linked fresh-chat fallback on 2026-12-10.
- [ ] Covered against two fake T3 Code servers.

### Blocked by

- 24
- 27
- 29

## 31. Move on screen: "Move here" and "Send to" [screen]

### What to build

The two actions the person uses. At the laptop, "Move here" on a ticket whose chat is on the desk Mac. At the desk Mac, "Send to <Mac>" to hand work off before leaving.

### Acceptance criteria

- [ ] A chat that runs on another Mac offers "Move here". A chat that runs on this Mac offers "Send to <Mac>". A ticket with several chats offers the action on each.
- [ ] Each is offered only when no run on the ticket on the source Mac is mid-turn, both Macs are reachable, the module has a git remote and the source can push. Otherwise it is shown unavailable with the reason.
- [ ] "Send to" is offered only for a Mac that already has the Module folder (spec decision 6) and accepts launches from other machines (ticket 41).
- [ ] When Move stops because both Macs changed the worktree, the message says nothing was changed and offers to launch a chat run on this Mac to resolve it, with a prompt that names both sides.
- [ ] Progress and failure are shown, and a failure says the chat is still running where it was.
- [ ] The actions have their state table and pass the interaction-design review.
- [ ] Covered in the browser suite with the other Mac's state supplied at the network boundary. The feature-map entries for ticket chat runs and for worktrees and changes are updated.
- [ ] The ticket adds its lines to the two-Mac checklist.

### Blocked by

- 30
- 41

## 32. Clone or choose a folder when Move needs one [screen]

### What to build

"Move here" on a Mac that lacks the module's folder asks the person to clone or choose a folder first, then finishes.

### Acceptance criteria

- [ ] "Move here" on a Mac without the Module folder asks the person to clone the repository or choose an existing folder.
- [ ] Clone uses the remote recorded on the board and a folder the person chooses.
- [ ] Clone happens only on the Mac the person is at.
- [ ] Clone goes through the one approved way Ticketry talks to git.
- [ ] After the folder exists, Move finishes without being started again.
- [ ] The step has its state table (cloning, clone failed, folder is not that repository) and passes the interaction-design review.
- [ ] The ticket adds its lines to the two-Mac checklist.

### Blocked by

- 31

---

# Step 4: the rest

## 33. Launch a run on another Mac [screen]

### What to build

New runs start on the Mac the person is on unless they pick another. Picking another sends a launch request over the sync link, and that Mac performs the ordinary launch itself, so the run behaves like one started there.

### Acceptance criteria

- [ ] The launch menu lists Board Macs among the devices. The default stays the Mac the person is on.
- [ ] Another Mac is offered only while it is reachable, has the Module folder and accepts launches from other machines (ticket 41).
- [ ] Choosing it sends a launch request over the sync link, naming the Person who asked. That Mac's Ticketry performs the launch with its own provider sign-ins and folders, and with the launch defaults of the Person who asked.
- [ ] The run records the Person who asked.
- [ ] A request repeated after a lost answer starts one run, not two.
- [ ] The run row, the per-run MCP server and the watcher are local to the Mac that runs the agent. Nothing crosses machines for MCP.
- [ ] The run then appears on the asking Mac with its Mac's name, and its chat opens in the tab.
- [ ] A refusal on the other Mac reaches the asking Mac with a reason a program can read (not accepting launches, no Module folder, no usable provider sign-in) and names the Mac.
- [ ] The launch-request handler does not depend on a window.
- [ ] The menu has its state table and passes the interaction-design review.
- [ ] Covered on the two-board seam and in the browser suite. The agent launch feature-map entry is updated.
- [ ] The ticket adds its lines to the two-Mac checklist.

### Blocked by

- 24
- 28
- 41
- CDN-3619

## 34. State moves reach the workflow chat on another Mac

### What to build

Until now a move that must first end or continue the ticket's Workflow chat on another Mac was refused. With requests between Macs in place, the move asks that Mac to do it, so the workflow carries on without the person walking over.

### Acceptance criteria

- [ ] A replacing move whose Workflow chat is on another Mac asks that Mac to end it, and then proceeds.
- [ ] A handoff move whose Workflow chat is on another Mac asks that Mac to deliver the prompt to it.
- [ ] While that Mac is unreachable the move is refused, in the way a missing chat host is refused today, and the reason names the Mac.
- [ ] The earlier refusal from ticket 23 no longer appears when the Mac is reachable.
- [ ] These requests are not launches: a Mac that does not accept launches from other machines still honours them.
- [ ] Added chats on either Mac are untouched.
- [ ] When two Workflow chats are live, a replacing move ends both and a handoff move continues one (spec decision 11).

### Blocked by

- 33

## 35. Clone a module's repository from the launch flow [screen]

### What to build

On a Mac without a module's repository, the person can clone it from the remote the other Mac uses, so they can run work here.

### Acceptance criteria

- [ ] Launching on this Mac for a module with no Module folder offers to clone it or choose a folder.
- [ ] Clone uses the remote recorded on the board, on the Mac the person is at, into a folder they choose.
- [ ] After the clone the launch can go ahead on this Mac.
- [ ] The step reuses the clone built for Move and passes the interaction-design review.
- [ ] The feature-map entries for agent launch and for module folders and trust are updated.

### Blocked by

- 32
- 33

## 36. Keep Ticketry running in the background [screen]

### What to build

A Mac that shares the board keeps syncing after its window is closed, and keeps accepting launches when its switch allows (ticket 41). One Settings switch, "Keep Ticketry running in the background", decides it. This is the interim the person chose; the parked Story CDN-3646 later replaces it with a separate program.

### Acceptance criteria

- [ ] The switch is in Settings and is off by default. With it off, Ticketry behaves as today.
- [ ] With it on, closing the window keeps Ticketry running.
- [ ] Ticketry stays in the Dock with no window, and clicking the icon brings the window back. There is no menu-bar item.
- [ ] Quit really quits, and other Macs then show this Mac as unreachable.
- [ ] With no window Ticketry is whole, with no reduced mode: it takes agent ticket moves over MCP, runs workflow auto-start, watches chats and ingests hooks.
- [ ] Sync and launches from another Mac with the window closed need no code here, because tickets 3, 14 and 33 never depend on a window. They are checked on the two-Mac checklist once those tickets have landed.
- [ ] It is one process. The database keeps one owner and the data-directory lock is unchanged.
- [ ] Switching board sharing on turns the switch on, and the confirmation says so.
- [ ] The switch has its state table and passes the interaction-design review.
- [ ] The Settings browser suite covers the switch and that board sharing turns it on. The feature-map entries for Settings and for startup and service health are updated.
- [ ] Close keeps running, Dock reopen, Quit, and sync and launch with the window closed are added to the two-Mac checklist.

### Blocked by

- 15

## 37. Start hidden at login

### What to build

A Mac the person restarted is back on the board without their opening anything.

### Acceptance criteria

- [ ] With the switch on, Ticketry starts hidden when the person logs in.
- [ ] With the switch off, it does not start at login, and switching it off removes the login item.
- [ ] Development builds, and launches with a data-directory override, never install a login item.
- [ ] An app update restarts the windowless Ticketry.
- [ ] Hidden start at login and the update restart are added to the two-Mac checklist.

### Blocked by

- 36

---

# Added 2026-12-10

## 38. Several chats on one ticket [seam]

Alongside step 1. Needs no sync.

### What to build

Replace the one-live-agent rule on one Mac (H6, H9, H11, H13, H14; spec section "Chats on a ticket"). A ticket can have any number of live runs. Starting one never ends another. Each run records whether it is the ticket's Workflow chat, and a state move acts on that one only. A closed state ends them all.

### Acceptance criteria

- [ ] A person can start a run on a ticket that already has a live run, through Run item, Run now, the launch menu and the MCP `run_now` tool. Both run, and the start ends nothing.
- [ ] Each run records, when launched, whether it is the Workflow chat. A run started by a state move, by auto-start or by a Graph Run is one. A run a person starts is one only when the ticket has no live Workflow chat. The mark never changes.
- [ ] A handoff edge continues the Workflow chat in its own session. A replacing edge ends it, waits for confirmed cleanup, and starts the destination's run as the new Workflow chat. Neither touches an Added chat.
- [ ] A move into any state of a closed group ends every live run on the ticket.
- [ ] Ending one run, by its End action or by `terminate_current_run`, leaves the ticket's other runs live.
- [ ] All runs on a ticket work in the ticket's one worktree and branch.
- [ ] Graph Run launches, retries and serial frontiers follow the same rule.
- [ ] Each existing refusal (`previous_agent_not_ended`, `previous_run_unconfirmed`, `chat_host_unavailable`) is either kept for the Workflow chat or removed, and a start by a person is never refused because another run on the ticket is live.
- [ ] A new decision record replaces ADR 0013 and says what became of each of its rules.
- [ ] The glossary gains Workflow chat and Added chat, and loses "One live agent".
- [ ] The agent-execution integration tests that hold the old rule are rewritten to this one.
- [ ] Both hosts follow the rule. Nothing else is added for terminal runs.
- [ ] The feature-map entries for agent lifecycle and status and for dependency graph runs are updated.

### Blocked by

None. Can start immediately.

## 39. Several chats on one ticket, on screen [screen]

Alongside step 1.

### What to build

What a person sees when a ticket has more than one live chat: a tab for each, a Stories row that does not hide any of them, and a start action that reads as adding a chat.

### Acceptance criteria

- [ ] Each live run on a ticket has its own tab, and the tabs can be told apart. The Workflow chat is marked.
- [ ] Starting a chat on a ticket that already has a live one is offered wherever starting is offered, and its wording says it adds a chat. Nothing says "replace".
- [ ] The Stories row for a ticket with several live runs shows that there are several and which need attention.
- [ ] Ending one chat leaves the other tabs as they were.
- [ ] After a move into a closed state, every chat tab on the ticket shows as ended.
- [ ] The tabs and the Stories row have their state tables (one chat, several, one needing attention, one ended among live ones) and pass the interaction-design review.
- [ ] The feature-map entries for ticket workspace tabs, ticket chat runs and agent chat, and their browser suites, are updated.

### Blocked by

- 38

## 40. People on a board [seam]

Step 1.

### What to build

A shared board can hold several people's Macs, so it needs to know whose Mac each one is. A Person is a name and an identity and nothing else: no sign-in, and nothing is ever checked against it (H1; spec decision 8).

### Acceptance criteria

- [ ] A Person has an identity and a name, and syncs with the board.
- [ ] Each Board Mac belongs to one Person. Two Board Macs can belong to the same Person.
- [ ] Each change records the Person of the Board Mac that made it.
- [ ] History lines and state moves name the Person as well as the Mac.
- [ ] The classification marks synced rows that belong to a Person. A board reads and writes only the rows of its own Person, and a test shows another Person's rows are never changed by it.
- [ ] People are read and renamed through the generated GraphQL for the Person model.
- [ ] A Person whose last Mac was removed still appears by name in history.
- [ ] No operation is refused because of who asks.
- [ ] The glossary gains Person, and says it is not an account.
- [ ] Both editions behave the same.

### Blocked by

- 4
- 8

## 41. A Mac accepts or refuses launches from other machines [screen]

Before step 3, because "Send to" in ticket 31 already obeys it. It needs only step 1.

### What to build

The person at a Mac decides whether others can start work on it. One switch on that Mac, "Accept launches from other machines" (H5). "Send to" is ticket 31 and the launch request is ticket 33.

### Acceptance criteria

- [ ] The switch is in Settings. It is per Mac, only that Mac can change it, and it never syncs as board data.
- [ ] It is off by default (spec decision 10).
- [ ] The confirmation for switching sharing on, and for joining, offers it.
- [ ] The Mac reports its value to the other Macs with its reachability, and a change reaches them within a few seconds while connected.
- [ ] Another Mac's value can be read, so that tickets 31 and 33 can leave that Mac out of their menus.
- [ ] A check exists that a request handler calls before starting work for another Mac, and it answers with a reason a program can read.
- [ ] A request to end or continue a chat is never refused by it.
- [ ] The wording does not present the switch as a security control.
- [ ] The switch has its state table and passes the interaction-design review.
- [ ] The Settings browser suite covers it, the board sharing feature-map entry is updated, and the ticket adds its lines to the two-Mac checklist.

### Blocked by

- 11
- 16
