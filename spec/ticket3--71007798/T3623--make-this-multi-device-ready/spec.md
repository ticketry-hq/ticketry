# CDN-3623 Make this multi-device ready: specification

Written 2026-12-09 from the grill decisions (numbered 1 to 35 in the "Grill outcome" section of the ticket and in `grill-decisions.md`, cited here as "decision N"). Facts about T3 Code come from `t3-multi-device-facts.md` and `t3-carry-ticketry-traffic.md`: they were read in T3 Code's source at 0.1.14 and never run. All three files are in the ticket's design directory, beside this file (`spec.md`).

Where this spec settles something the person was not asked, the line is marked **(spec decision)**. They are listed again under Further Notes so they can be overturned in one place.

## Problem Statement

I use Ticketry on more than one Mac. Today each Mac is an island. The board, the workflows, the documents and the running chats all live in one database and one set of folders on one machine. When I walk from my desk Mac to my laptop I find a different board, or none. To carry on I have to go back to the first Mac, or remember what I was doing and rebuild it by hand.

In my words: "I wanna be machine agnostic. I should be working on my mac and then should be able to continue on my laoptop and not even notice that I switched the machine."

I do not want a "home machine" that I have to keep awake or think about.

## Solution

My Macs share one board. Every Mac holds a full copy and can change it at any time, including while the others are off. When the Macs can reach each other, their changes merge by fixed rules with no prompt. No Mac is special.

The Macs reach each other through the link I already have between my own T3 Code apps. Ticketry adds no pairing, no account and no network listener of its own.

Running work stays on the Mac that started it. From any other Mac I see that chat live and can type into it. One action, **Move**, brings a ticket's code and its chat to the Mac I am on. I can also start a chat run on another Mac from the launch menu.

It arrives in four steps, each usable by itself (decision 35):

1. **Board sync.** Tickets, workspace setup, preferences, where I was, documents and attachments.
2. **Live chats.** A chat running on another Mac is shown live and takes typing.
3. **Move.** Code through the git remote, and the conversation, in one action.
4. **The rest.** Launching on another Mac, cloning a missing repository, and syncing with the window closed.

In steps 1 to 3 the Macs sync only while Ticketry is open on both. Step 4 removes that limit.

## User Stories

### Sharing the board

1. As a person with two Macs, I want to switch on board sharing on a Mac in Settings, so that nothing leaves a Mac until I decide it should.
2. As a person with two Macs, I want Settings to list the Macs already linked in my T3 Code, so that I pick a Mac by name and type no address or code.
3. As a person setting up sharing, I want Ticketry to tell me exactly what is missing on each Mac (My T3 Code mode, T3 Code's "Linked environments" setting, a full-access link in each direction, the preview tunnel, the sign-in's permissions), so that I can fix it in T3 Code myself.
4. As a person setting up sharing, I want Ticketry never to change my T3 Code's settings or links, so that my T3 Code stays under my control.
5. As a person joining a Mac to a board, I want to be told before I confirm that this Mac's own board will be replaced by the other Mac's board, so that I do not lose work by surprise.
6. As a person joining a Mac to a board, I want this Mac's old board saved as a backup file whose location I am shown, so that I can get it back.
7. As a person joining a Mac to a board, I want the join refused while an agent is running on this Mac, so that no live run loses its ticket.
8. As a person with more than two Macs, I want to add a third Mac the same way, so that the number of Macs does not change how it works.
9. As a person, I want to switch sharing off on a Mac and keep that Mac's copy of the board, so that leaving is safe.
10. As a person who has lost or sold a Mac, I want to remove it from the board from another Mac, so that the remaining Macs stop waiting for it.
11. As a person, I want both editions to behave the same way here, so that the edition I build does not change whether my Macs can share.

### Working on any Mac

12. As a person, I want every Mac to show the same projects, modules, tickets, states, order and descriptions, so that I can pick up any ticket anywhere.
13. As a person, I want to create, edit, reorder, move, archive and delete tickets on a Mac while the other is off or unreachable, so that I am never blocked by a machine I am not at.
14. As a person, I want a change made on one Mac to appear on the other within a few seconds while both are connected, so that the two feel like one board.
15. As a person, I want workflows, issue types, labels, prompts and launch rules to be the same on every Mac, so that a ticket behaves the same wherever I move it.
16. As a person, I want my keyboard shortcuts, default host, launch defaults and model list to be the same on every Mac, so that I set them once.
17. As a person, I want a ticket's key (for example CDN-3623) to be the same on every Mac and never change, so that I can refer to a ticket by its key.
18. As a person creating tickets on two Macs while they are apart, I want each to get a key at once and no two tickets ever to share a key, so that I never have to renumber.
19. As a person, I accept gaps and out-of-order keys, so that numbering never needs the other Mac.
20. As a person, I want folder locations, provider sign-ins and other facts about a machine to stay on that machine, so that one Mac's paths never break another.
21. As a person on a Mac that does not have a module's code, I want the board for that module to work anyway, so that I can plan without the repository.

### Changes made apart

22. As a person who edited different fields of one ticket on two Macs, I want both edits kept, so that nothing I typed is lost.
23. As a person who edited the same field on two Macs, I want the later edit to win without a prompt, so that I am never asked to settle a clash.
24. As a person, I want "later" to be right even when my Macs' clocks disagree a little, so that an edit I made after seeing the other Mac's edit always wins.
25. As a person who deleted a ticket on one Mac and edited it on the other, I want the ticket kept, so that an edit is never silently thrown away with its ticket.
26. As a person who moved a ticket to another state while apart, I want that move kept even if the other Mac's changes would have blocked it, so that my work is not undone by a rule that did not apply when I made the move.
27. As a person, I want each silent settlement to leave a line in the ticket's history saying what was settled and which Mac's value was replaced, so that I can see what happened.
28. As a person who reordered a list on two Macs, I want one whole order to win, so that I never see a scrambled mix of the two.
29. As a person, I want an automatic launch caused by a state move to happen once, on the Mac where I made the move, so that two Macs never start two agents for one move.
30. As a person, I want a ticket that somehow has a live agent on two Macs to show both and end neither, so that no agent is killed by a merge.

### Where I was

31. As a person sitting down at another Mac, I want it to open on the project, module, ticket and tab I last had open anywhere, so that I continue without finding my place.
32. As a person, I want the Mac I touched last to set where I am, so that the answer is always "where I last was".
33. As a person with Ticketry visible on two Macs at once, I do not want one window to jump while I use the other, so that a second screen stays where I left it until I come to it.
34. As a person, I want window layout such as pane sizes to stay per Mac, so that a laptop and a large display each keep a layout that fits.

### Documents and attachments

35. As a person, I want a ticket's design-directory files to be on every Mac that has the module folder, even though git ignores them, so that specs and notes follow the ticket.
36. As a person, I want a ticket's attachments to be on every Mac, so that a screenshot attached on one Mac opens on the other.
37. As a person on a Mac that has no module folder yet, I want that module's documents to arrive when I choose its folder, so that choosing a folder is all I have to do.
38. As a person who changed the same document on two Macs while apart, I want the later version to win, a history line to name the file, and the replaced version to stay recoverable for a while, so that a silent settlement cannot destroy a document for good.
39. As a person, I want an agent's document changes on one Mac to show in the open document on the other, through the same external-change behaviour I have today, so that documents feel live.

### When something is wrong

40. As a person, I want to see nothing about sync while it works, so that the board is not cluttered with status.
41. As a person, I want a footer notice while a Mac is unreachable, so that I know the other Mac will not see my changes yet.
42. As a person, I want runs on an unreachable Mac to show their last known state, marked as last known, so that I am not shown stale state as current.
43. As a person whose Macs run different Ticketry versions, I want sync to pause and a notice to name the Mac to update, so that two versions never corrupt each other's data.
44. As a person, I want each Mac to keep working alone while sync is paused or the link is down, and to catch up by itself afterwards, so that I never have to restart anything.
45. As a person whose T3 Code link was removed or downgraded, I want the notice to say that and what to do in T3 Code, so that I am not left guessing.

### Live chats

46. As a person, I want a ticket whose chat runs on another Mac to show that chat in its tab, live, so that I can follow it from where I am.
47. As a person, I want to type into that chat from this Mac, so that I can answer the agent without walking to the other Mac.
48. As a person, I want each run to say which Mac it is on, so that I know where the work is happening.
49. As a person, I want a terminal run on another Mac to show its Mac and status only, so that I know it exists without expecting a terminal here.
50. As a person whose other Mac runs a T3 Code version this Ticketry cannot show, I want the tab to say so and offer to open the chat in T3 Code, so that I am not shown a broken page.
51. As a person, I want the run's lifecycle badge to follow the run on the other Mac while connected, so that the Stories pane is right on both Macs.

### Move

52. As a person at my laptop, I want one "Move here" action on a ticket whose chat is on my desk Mac, so that the code and the conversation arrive together.
53. As a person at my desk Mac, I want "Send to <Mac>" for the same thing in the other direction, so that I can hand work off before I leave.
54. As a person, I want Move offered only when the agent is not in the middle of a turn, so that a turn is never cut off.
55. As a person with uncommitted changes, I want Move to make a checkpoint commit on the ticket's own branch with a clear "sync checkpoint" message and push it, so that nothing uncommitted is left behind.
56. As a person, I want ignored files such as `.env` left where they are, so that secrets do not travel.
57. As a person, I want code to travel only through the git remote, so that my Macs never exchange code directly.
58. As a person whose two Macs both changed the ticket's worktree, I want Move to stop before changing anything on either Mac and say so, so that nothing is overwritten.
59. As a person stopped by that, I want an offer to launch an agent to resolve the conflict, so that I have a way forward in one click.
60. As a person moving to a Mac that has the module folder but no worktree for the ticket, I want Move to create the worktree from the pushed branch, so that I do not prepare anything by hand.
61. As a person moving to a Mac that lacks the module folder, I want to be asked to clone or choose a folder first, so that Move can then finish.
62. As a person, I want Move refused with a plain reason when the module has no git remote, I cannot push, or the other Mac is unreachable, so that I know why it is unavailable.
63. As a person, I want the moved chat to stay one conversation in one tab with its history, so that a Move does not look like a new chat.
64. As a person, I want a failed Move to leave the chat running where it was, so that a failure costs me nothing.

### Launching on another Mac

65. As a person, I want new runs to start on the Mac I am on unless I pick another, so that the default is never a surprise.
66. As a person, I want the launch menu to offer another Mac only while it is reachable and has the module folder, so that I am never offered a launch that cannot work.
67. As a person, I want a run on another Mac to use that Mac's Ticketry, provider sign-ins and folders, so that it behaves like a run I started there.
68. As a person, I want a move that must first end a live agent on another Mac to be refused while that Mac is unreachable, so that the one-live-agent rule holds across Macs.
69. As a person on a Mac without a module's repository, I want to clone it from the remote the other Mac uses, so that I can run work here.

### Window closed

70. As a person, I want a Mac that shares the board to keep syncing and accepting launches after I close its window, so that the Mac I left behind stays current.
71. As a person, I want that to start when I log in once a Mac shares the board, and not before, so that Ticketry runs in the background only when I asked for sharing.
72. As a person, I want Quit to really quit, so that I can stop it.

### Safety and proof

73. As a person, I want Ticketry's sync port to be reachable only from this Mac and to accept only a Ticketry that proves it came through my T3 Code link, so that another program on my Mac cannot read or change my board.
74. As a person, I want the T3 Code path proven on the T3 Code versions my Macs actually run before the rest is built on it, so that the build does not rest on a reading of source code.
75. As a person, I want a private-network connection used if T3 Code turns out not to carry the traffic, so that the story still lands.
76. As a developer, I want every database table classified as synced, per Mac or mixed, with a test that fails on an unclassified table, so that a new table cannot leak machine facts or be forgotten.
77. As a developer, I want tests that run two complete boards in one process, so that every merge rule is checked without two machines.

## Implementation Decisions

### Words

New terms for the glossary. They are added to the Studio and Rust context files when the first step lands.

- **Shared board:** the one board that several Macs hold in full and sync.
- **Board Mac:** one Ticketry data directory taking part in a shared board. It has a stable identity made when sharing is first switched on, a name, and the environment identity of its T3 Code. The glossary's "Membership" already means which work items belong to a collection, so the set of Board Macs is never called membership.
- **Sync link:** the connection between two Board Macs' Ticketry processes.
- **Move:** the action of decisions 32 to 34. It is never called a handoff. A Handoff edge and a Handoff note keep their meanings.
- **Resume point:** the synced record of where the person last was.
- **Number reserve:** the ticket numbers a Board Mac owns and may give out.

"Module folder" keeps its meaning: a per-Mac link from a module to a local path. It stays in local settings and never syncs (the existing decision record on profile-scoped module folders stands).

### Dependencies on work already ticketed

- CDN-3617 (more than one chat environment connected at once), CDN-3618 (chat devices in Settings), CDN-3619 (device choice at launch) and CDN-3620 (show which device a chat runs on) are in Implement. Steps 2 and 4 build on them and do not re-specify them. Board sync (step 1) does not depend on them.
- CDN-3619's launch request gains a device. This story adds Board Macs to the devices it can name.

### Rules from earlier plans that this story changes

- The attached-server rule that Ticketry contacts a chat server only at a loopback address is narrowed, not removed. Ticketry may also contact another Mac's T3 Code, only at the addresses its own T3 Code returned for a linked environment, and only after that server's descriptor reports the expected environment identity. The rule that credentials are sent only after the environment identity matches stands.
- The non-goal "an attached server on another machine" and the device-choice note "linked environments on other machines are not offered" are withdrawn for My T3 Code mode.
- The rules that Ticketry never starts, stops or signals the person's T3 Code, never changes its server-wide settings and never uses its data folder or its ports in tests all stand.
- The T3 Code version pin covers the built-in chat host only. In My T3 Code mode the version is whatever each Mac's T3 Code has updated to, and the two can differ.
- The built-in chat host gets none of this (decision 19).

### First, two runtime proofs

Nothing about T3 Code below has been run. Two proofs gate the work that rests on them.

**Proof 1, before step 1's connection work.** On the T3 Code versions installed on both of the person's Macs, show that a program that is not T3 Code's own client can: ask its own T3 Code for a client pairing to a linked environment; redeem that at the other Mac's T3 Code; and open the preview tunnel to a loopback port there, in both directions, for a long-lived two-way connection. The proof records:

- whether redemption needs DPoP;
- whether the minted session carries the terminal permission the tunnel needs when Ticketry's own sign-in does not hold it;
- whether the person's existing link (reported as access "auto") qualifies, or a full-access link is needed in each direction;
- how the connection behaves when idle under T3 Connect;
- how a listener can check, with its own T3 Code, that a dialler holds a valid session there (the proof of origin under "The connection");
- whether an embedded chat view on this Mac can sign in to the other Mac's T3 Code with such a credential and load a thread page from its address, which is not a loopback address. Step 2 rests on this, and it is inferred today.

If Proof 1 fails, decision 18's alternative applies: a private-network connection (same network or Tailscale). The sync link is written against a plain two-way byte stream, so the alternative replaces only the part that dials. Everything else in this spec is unchanged. That alternative needs its own listener and pairing and therefore its own short specification before it is built.

**Proof 2, before step 3.** Show how T3 Code's own thread move behaves when the code is already on the destination: whether it can land a conversation in a worktree that already exists there, what it does when its git bundle would be empty, and whether a second acceptance is asked for on the destination. Step 3's conversation part is chosen from the result (see Move).

### What each step carries

| Step | Carries |
| --- | --- |
| Before step 1 | Proof 1. |
| 1. Board sync | The table classification, change capture, stamps, merge and the applier. Ticket numbers. Ticket history. Board Macs with join, leave and remove. The listener, the dialler, proof of origin and the readiness check. The Settings section and the footer notices. Preferences and the Resume point. Documents and attachments. The run index with last known liveness, so a run on another Mac is listed with its Mac and status and the One live agent rule can be checked across Macs. |
| 2. Live chats | The chat view's session on another Mac's T3 Code. Pushed Run liveness from another Mac. The version message. |
| Before step 3 | Proof 2. |
| 3. Move | The worktree index and the per-module folder and remote facts. Fetch and fast-forward. Move itself. Clone, only where Move asks for it on the Mac the person is at. |
| 4. The rest | Launch on another Mac. Clone from the launch flow. Running with the window closed. |

In step 1, a replacing move whose live agent is on another Mac is refused with the reason that the agent runs on that Mac. Asking the other Mac to end it arrives with step 4's launch requests.

### Classifying the data

Every table and every column is classified as one of three kinds. A test fails when a table or column has no classification.

- **Synced:** board data. Projects, states, issue types and their transitions, labels, ticket labels, blockers, tickets, module presentation order, sprints and their goals and suggestions, launch bindings, the provider and model catalogue, synced settings, attachment records, the document index, ticket history, Board Macs, number reserves, the Resume point.
- **Per Mac:** terminal sessions, viewer leases, launch and cleanup effects, workspace operations, merge turns, launch material, stage-pipeline runs, chat-host journals and run servers, launch-policy decisions, the status feed's own log, migration ledgers, Module folders.
- **Mixed:** a synced row with per-Mac columns. Agent runs (the run index below), worktrees, the document index's root folder, an attachment's file location, a module's hidden-tab flag.

A row that is hidden per window or per profile stays per Mac. Provider activation follows the person and syncs; provider sign-ins stay per Mac (decision 8). The global MCP setup choice stays per Mac.

### Capturing and merging changes

- **Capture happens in the database transaction of the write, for every write path.** There are two write paths today (authored commands that own their transaction, and restricted model mutations) plus a few writes that skip both, such as attachments, blockers and tab order. Capture is therefore defined per table from the classification, not hand-written per command. **(spec decision)** The mechanism is database triggers generated from the classification; the first sync ticket confirms it on the two-backend test seam before anything else builds on it. That confirmation must show three things: every write path is captured, including the writes that skip the seam; the clock a test sets reaches the stamp; and a change applied from another Mac is not captured again as a local change. If it does not hold, capture moves into the two write paths and the stray writes are brought onto them.
- **Each synced field carries a stamp.** A stamp is a hybrid logical clock value plus the Board Mac's identity. Its wall-clock part comes from one clock source per backend that a test can set. A Mac's clock moves past any stamp it receives, so an edit made after seeing another edit always wins, whatever the two wall clocks say. For two edits made truly apart, the higher stamp wins and equal stamps are settled by Board Mac identity. A Mac whose wall clock is far ahead can win a clash it should have lost; that is accepted.
- **The change log is its own durable record.** The status feed's log is not used for sync: it is compacted after thirty days and some writes publish no fact to it. Each Mac remembers, per other Mac, how far that Mac has acknowledged, and keeps what an absent Mac still needs.
- **Applying a received change is an internal model operation below the public write seam.** It writes the winning field values directly, because decision 12 requires that a change made apart is kept even when this Mac's rules would refuse it. This is a recorded deviation from "one model-shaped write seam", with its evidence and a test that stops it spreading: only the sync applier may use it.
- **An applied change is announced like a local one.** The applier appends the ordinary status-feed facts so Studio refreshes through the path it already has. Families that publish no fact today (blockers, attachments) gain one.
- **Revisions stay local.** The per-project work-item revision and the per-issue-type workflow revision are this Mac's stale-write guards. They are not synced; an applied change takes a fresh local revision.
- **Identity.** Rows identified today by a local auto-increment number (ticket labels, blockers, issue-type transitions, launch bindings, model reasoning links) get a board-wide identity: the natural pair for pure link rows, a new stable identifier for the rest. Local numbers are never sent, and the public GraphQL that addresses a row by its local number keeps working on each Mac.
- **Deletes become tombstones** in the change log. A delete loses to an edit of the same row, or of anything beneath it, that the deleting Mac had not seen: the row is kept (decision 12). Stamps alone cannot tell "had not seen" from "earlier", so a tombstone records how far the deleting Mac had received each other Mac's changes when it deleted. A tombstone is kept until every Board Mac has acknowledged it.
- **Order.** A fractional rank is a field like any other; equal ranks are ordered by identity, and a rebalance is ordinary field edits. Integer orders that are rewritten as a whole (states, issue types, sprint goals) take one stamp per reorder, so the later whole reorder wins; readers tolerate equal positions and break ties by identity.
- **History.** Ticketry has no general ticket history today, only the record of state moves. This story adds a small synced ticket history and shows it in the ticket's Details. Each silent settlement writes one line: what was settled, which value won, and which Mac's value was replaced. Transition records sync into the same history.
- **State moves and launches.** A ticket's state is a field; the later move wins and both moves stay in history. A transition record carries the Board Mac that made it. Only that Mac judges it for automatic launch; every other Mac receives it already judged. The One live agent rule is checked against the synced run index. A replacing move whose live agent is on another Mac asks that Mac to end it, and is refused the way a missing chat host is refused today when that Mac is unreachable. Two live agents created by two moves made apart both keep running.

### Ticket numbers

- A project's numbers are owned in ranges. A Board Mac gives out only numbers it owns, so no agreement among all Macs is ever needed.
- At first join the joining Mac receives a range from the Mac it joins. While connected, a Mac that has used half of its reserve asks any reachable Mac for more. **(spec decision)** A reserve is 200 numbers per project per Mac.
- One Mac holds the open-ended tail of each project's numbers. This is bookkeeping, not a special role: any Mac can receive the tail, and removing a lost Mac from the board hands its ranges to the Mac that removed it.
- **(spec decision)** If a Mac uses its whole reserve for a project while no other Mac is reachable, creating a ticket in that project is refused with a message naming what to do. This is the one place decision 6 has a limit; provisional numbers were rejected in the interview.
- The existing invariant that a project's counter is at least its highest number is restated per range.

### Joining, leaving and versions

- Switching sharing on is per Mac (decision 15). A Mac that has it off has no sync listener at all.
- **The first Mac.** Switching sharing on, on a Mac that joins nobody, makes that Mac's board the shared board. It gets its Board Mac identity, starts stamping changes from that moment, owns every project's whole number range, and opens the listener. Nothing else changes for the person. Sharing must be on, on the Mac being joined, before another Mac can join it.
- **Join.** The person, on the joining Mac, picks a Mac and confirms. Both must be reachable. The joining Mac must have no live agent. Its whole database is copied to a backup file in its data directory and the location is shown. Its synced tables are replaced by a snapshot of the other board; its per-Mac rows that pointed at its old board are dropped (they remain in the backup). Module folders are then chosen again for the joined board's modules.
- **Leave.** Switching sharing off keeps the copy, hands back the number reserve when connected, and stops the listener.
- **Remove.** From another Mac, the person removes a Mac that will not return. Its ranges move to the remover, and tombstones stop waiting for it.
- **Version.** There is no single schema version today. Two Macs sync only when their sync format version and their ordered set of applied migrations are equal. Otherwise sync pauses, and the notice names the Mac with the older Ticketry (decision 16). It resumes by itself when they match.

### The connection

- **Listener.** A Board Mac opens one TCP listener bound to loopback only, chosen from a short fixed list of ports that avoids T3 Code's. It exists only while sharing is on.
- **Dialling.** Ticketry asks its own T3 Code for a client pairing to the other Mac's environment, redeems it at the other Mac's T3 Code, and opens the preview tunnel to the other Ticketry's listener. Each pair of Macs keeps one sync link with keepalives. Either side may dial.
- **Proof of origin (decision 21).** Nothing is accepted before the dialler proves it holds a valid session on the listening Mac's T3 Code, which the listener checks with its own T3 Code. At first join both sides then store a pair key, and every later connection needs it from both sides. The exact proof is fixed by Proof 1. The earlier "no security work for now" answer does not apply here.
- **Readiness.** Ticketry reads, and never changes, what its own T3 Code reports: My T3 Code mode, Linked environments, the link and its access in each direction, the preview tunnel, and the permissions on its own sign-in. A sign-in that lacks a needed permission is fixed by connecting again with a new pairing link. Settings shows what is missing per Mac.
- **Secrets** stay in private files in the data directory beside the attached-server record and are never reachable through GraphQL.
- **Status.** Per-Mac reachability is its own status and never becomes Studio's service health, like chat-host status today. Studio's footer gains a notice area, shown only for: a Mac unreachable, sync paused for version, and the link not qualifying.

### Public surface

- The list of Board Macs and their status is read through the generated GraphQL for the Board Mac model.
- Join, leave, remove and Move cannot be expressed as model CRUD because each spans two Macs. They are named domain operations, recorded in the operation registry with that reason, and the registry stays equal to the live mutation surface.
- Credentials and pairing never pass through GraphQL; they stay behind desktop commands, as the chat server's do.
- No MCP tool is added. An agent keeps using the Ticketry of the Mac it runs on (decision 26).

### Preferences and where I was

- Synced settings: keyboard binding overrides, launch defaults including the default host, and the provider and model catalogue. A Binding override was "host-level"; it becomes board-wide, and the glossary entry changes.
- Appearance has no stored setting today, so there is nothing to sync. If one is added it is synced.
- **Resume point.** Today the open module, the selected ticket per module and the workspace target live in the browser's local storage, and the open project is not stored at all. This story adds a synced Resume point: open project, open module, selected ticket per module, and each ticket's active tab. The last Mac touched sets it (decision 10).
- **(spec decision)** The value syncs live, and a Mac adopts it when Ticketry starts or its window becomes active after another Mac set a later one. A window in the background does not move.
- This amends the one-holding decision record: the Client store's navigation fields may be set from the person's own choice made on another Mac. The amendment is written as a decision record in the same change. Layout fields stay per Mac.
- A ticket's tab order already lives on the ticket and syncs as a field. It refers to runs by run identity and to documents by path within the design directory, both of which mean the same thing on every Mac.

### Documents and attachments

- Attachment bytes live under the data directory, so they sync to every Board Mac regardless of folders.
- Design-directory files sync to every Board Mac that has the Module folder. On a Mac without it, the files wait in that Mac's sync store and are written out when a folder is chosen. Step 1 therefore relies only on the existing Module folder choice, not on clone.
- Files travel over the sync link by content digest. The document index stays the registry; its root folder column is per Mac.
- A file is one field: the later version wins whole, with a history line naming the file. **(spec decision)** The replaced version is kept in the sync store for thirty days. There is no screen for recovering it in this story.
- **(spec decision)** A file over 50 MB is not synced, and the history line says so.
- Where a module's design directory is tracked by git and not ignored, its files would travel by two routes. Sync leaves such a directory to git: it sends only files that git ignores or does not track there.
- Sync watches the design directories of the board's tickets on a Mac, not only those of tickets with a live run as today. A file written by sync reaches an open editor through the existing external-change behaviour, and a save still uses the Document revision digest.

### Runs, worktrees and live chats

- **Run index.** A run is owned and written by one Board Mac. Other Macs hold a read-only copy of: identity, ticket, host kind, provider, model, Launch state, the T3 environment and thread, the owning Mac, and last known liveness. Local facts (working folder, tmux session, provider session) are never sent.
- **Only the owner acts on a run.** Recovery, reconciliation, cleanup, the chat watcher and the lost-run checks on a Mac act only on runs that Mac owns. A copy of another Mac's run is never ended, marked lost or cleaned up here, whatever this Mac can or cannot see of its terminal or thread. The two-backend seam has a test for this: restart one backend while the other owns a live run, and the run stays live on both.
- **Run liveness** from another Mac is pushed over the sync link into the status feed's existing path, so it stays a pushed value with one holding. While the owning Mac is unreachable the last value is shown as last known.
- **Worktree index.** The board records, per Board Mac, which tickets have a worktree, its branch and head, and whether it was made by Ticketry or adopted from T3 Code. Paths stay per Mac. The board also records, per module and Mac, whether a Module folder exists and the repository's remote address, without the path.
- **Live chat.** A chat tab for a run on another Mac holds its own client session on that Mac's T3 Code, obtained through the person's own T3 Code, and loads that server's chat page for the thread. That is what makes it typeable; through this Mac's server alone it would be read-only. Each environment keeps its own web data store, as CDN-3617 requires. The page's start-up script is tied to a T3 Code version, so a version this Ticketry does not support shows the plain message and the "Open in T3 Code" offer.
- **Terminal runs** get the owning Mac and status in the index and nothing else (decision 5).

### Move

- Offered on a chat run that is not mid-turn, when both Macs are reachable, the module has a git remote and the source can push. Otherwise it is shown unavailable with the reason.
- Order of work, so that "stop, change nothing" is true:
  1. The destination reports its state for the ticket: Module folder present, worktree present, branch head, uncommitted changes.
  2. If the destination has uncommitted changes, or commits the source does not have, Move stops here. Nothing has changed on either Mac. The message says so and offers to launch a chat run on this Mac to resolve it, with a prompt that names both sides.
  3. The source makes the checkpoint commit if needed and pushes the ticket's branch.
  4. The destination fetches and fast-forwards its worktree, or creates the worktree from the pushed branch. If the Module folder is missing and the person is at the destination, it first asks to clone or choose a folder. "Send to" is offered only when the destination already has the Module folder.
  5. The conversation moves.
  6. The source's run ends with the reason "moved", and the destination's run records which run it continues, so the ticket shows one conversation in one tab and One live agent holds throughout.
- **The conversation part** uses T3 Code's own thread move, started from the person's click, because it is the only thing that carries a conversation between two T3 Code servers. By step 5 the code is pushed and the tree is clean, so T3 Code's bundle carries no code. Proof 2 decides which of these is built: the thread lands in the tracked worktree; or T3 Code makes its own worktree and Ticketry adopts that one as the ticket's worktree on the destination. If neither works, the conversation does not move in this story: a new chat run starts on the destination in the tracked worktree with a first message pointing at the earlier chat, which stays readable. That fallback must be put to the person before it is built.
- A failure at any step leaves the run live on the source. Steps 3 and 4 are safe to repeat.
- Ticketry gains fetch, fast-forward and clone, through the one approved way it talks to git today.

### Launching on another Mac

- The asking Mac sends a launch request over the sync link. The Mac that will run the agent performs the ordinary launch itself, so the run row, the per-run MCP server and the watcher are local to it and nothing crosses machines for MCP.
- A Mac is offered only while reachable and holding the Module folder (decision 25). The default stays the Mac the person is on.
- Clone always happens on the Mac the person is at, into a folder they choose, from the remote recorded on the board.

### Window closed

- **(spec decision)** Decision 22 is met by keeping the one Ticketry process alive without a window, started hidden at login once the Mac shares the board, and not by a second process. The database keeps exactly one owner and the data-directory lock is unchanged.
- Closing the window no longer quits on a Board Mac. Quit quits, and other Macs then show that Mac as unreachable.
- An app update restarts the hidden process.

### Feature map and structure

- New feature-map entry and browser suite for board sharing. Entries that change: Settings, shell layout and footer, startup and service health, ticket details, descriptions and documents, module folders and trust, agent launch, agent chat, ticket chat runs, agent lifecycle and status, worktrees and changes.
- New Rust code is a new crate in the worktracking tier for change capture, merge and the applier, and a new crate in the execution tier for the sync link and its T3 Code dialler. The chat-host crate gains only the T3 Code calls it lacks. New Studio code is a new feature folder for board sharing.

## Testing Decisions

A good test here acts only through what a person or another Mac can observe: public GraphQL, the status feed, files on disk, git state and the screen. It never reads stamps, the change log or the applier directly, so the merge mechanism can be replaced without rewriting tests.

The person confirmed these seams on 2026-12-09.

**One new seam: two Macs in one test.**

- Two complete Ticketry backends in one Rust test, each with its own temporary data directory and database, joined by a sync link.
- Tests act on each backend through public GraphQL and then check that both boards agree.
- The sync link is a plain byte stream, so the same suite runs over an in-memory pipe and over the fake T3 Code tunnel. Each backend's clock is set by the test.
- It covers every board rule: per-field merge, clock skew, delete against edit, state moves made apart, single judging of automatic launch, whole-order reorders, ticket numbers and reserve refill and exhaustion, history lines, join with backup, leave and remove, version pause and resume, catching up after a long absence, documents and attachments including a Mac with no Module folder, the Resume point, and the classification test.
- Prior art: the full-stack tests that initialise the whole backend over a temporary data directory and call the GraphQL API, including the test that concurrent creates share one sequence. Nothing runs two databases in one test today.

**Existing seams, reused.**

- **The fake T3 Code server** in the chat-host tests, two of them, with client pairing, token redemption and the tunnel route added. Used for the connection, proof of origin, readiness checks, live chat sessions, launch on another Mac, and the T3 Code side of Move. Prior art: the attached-launch tests (a server found again on another port), the attached-host test that no credential goes to another environment, and the chat fixture.
- **Real temporary git repositories** sharing one bare remote, for Move's code part: checkpoint, push, fast-forward, new worktree, and the both-sides-changed stop that changes nothing. Prior art: the worktree creation tests, which state that nothing simulates git.
- **Browser feature suites**, with the other Mac's state supplied at the network boundary the way hosted chats are today. Used for the Settings list and what-is-missing messages, the join confirmation, the footer notices, ticket history lines, the device shown on a run, the launch menu and the Move action with its refusal reasons. The interaction-design review is run for each of these screens.

**The real T3 Code path.**

- A written two-Mac checklist, run by hand on the person's Macs at the end of each delivery step, starting with Proof 1.
- An opt-in live test that links two scratch T3 Code servers on scratch ports with scratch data folders, never run by default. Prior art: the opt-in live sidecar tests. It is dropped if T3 Code's command line cannot link two servers without a prompt; that has not been checked.
- No automated test touches the person's T3 Code, its data folder or its ports.

**Reuse before writing code.**

1. Which existing module can do this? The status feed carries applied changes to Studio. The chat-host crate already signs in to T3 Code and speaks its protocol. The worktree code already commits and pushes. The document registry and watcher already track design-directory files. The footer, chat-host status and user notices already carry status to Studio.
2. What can be configuration or generated? The table classification drives change capture. Board Macs are read through generated GraphQL.
3. What is new? Stamps and merge, the applier, number reserves, the sync link and its dialler, ticket history, the Resume point, Move, and running without a window.

## Out of Scope

- Phones, Linux, Windows and cloud machines (decisions 1 and 2).
- Other people, accounts and permissions (decision 3).
- The built-in chat host (decision 19).
- Anything new for terminal runs beyond showing their Mac and status (decision 5).
- Merging two existing boards at first join (decision 14).
- A code-only sync action, and code travelling directly between Macs (decisions 29 and 32).
- Work that follows the person automatically without Move.
- A cloud relay built by Ticketry.
- A screen for recovering a replaced document version.
- Changing, starting or stopping the person's T3 Code, or forking or patching T3 Code.
- How a second Mac gets the Pocock build. Today it is a hand-repackaged app; the manual checklist needs it solved by hand.
- The private-network connection, unless Proof 1 fails; it then needs its own specification.
- Implementation tickets. They are written in the Tickets stage.

## Further Notes

**Spec decisions the person has not seen.** Each can be overturned without changing the rest.

1. Change capture by generated database triggers, confirmed first on the new test seam.
2. A reserve of 200 ticket numbers per project per Mac, and refusal to create a ticket when a reserve runs out with no Mac reachable.
3. The Resume point is adopted when Ticketry starts or its window becomes active, not while a window is in the background.
4. A replaced document version is kept thirty days with no recovery screen; files over 50 MB do not sync.
5. Decision 22 is met by one windowless process, not a separate background service.
6. A new, small ticket history, because none exists to hold decision 12's lines.
7. "Send to" needs the Module folder on the destination; clone happens only on the Mac the person is at.

**Risks.**

- Everything about T3 Code is unproven until Proof 1 and Proof 2 run. Proof 2 can leave Move without a way to carry the conversation.
- The person's T3 Code updates by itself. A T3 Code update can break the sync link or the chat page on one Mac. The readiness check and the version message are the only defences.
- The existing link is reported as access "auto"; a full-access link in each direction may be needed, which the person sets up in T3 Code.
- Twenty-one places in the code assume one writer (ticket numbers, revisions, ranks, hard deletes, local auto-increment keys, the status log's cursor, automatic launch from transition records and others). Step 1 is the largest part of this story, as the person was told.
- A Mac with a wrong clock can win clashes it should lose.

**Corrections to existing documents, to make in the same change.**

- The context map says the status feed publishes only committed state moves. The code now publishes work-item, sprint, document and worktree facts.
- The Rust context file's process notes predate the in-process MCP listener.
- No tracker or triage-label configuration exists under `docs/agents`; the `ready-for-agent` label was applied as a Ticketry tag. Running `/setup-matt-pocock-skills` would record the tracker and label vocabulary for later stages.

**Related:** CDN-3613 and CDN-3615 to CDN-3620 (chat devices), CDN-3622 (closing a chat), and the plans dated 2026-12-07 and 2026-12-09 for the chat host, the attached server and the device choice.