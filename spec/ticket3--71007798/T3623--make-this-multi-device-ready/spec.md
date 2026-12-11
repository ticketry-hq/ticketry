# CDN-3623 Make this multi-device ready: specification

Written 2026-12-09 from the grill decisions (numbered 1 to 35 in the "Grill outcome" section of the ticket and in `grill-decisions.md`, cited here as "decision N"). Facts about T3 Code come from `t3-multi-device-facts.md` and `t3-carry-ticketry-traffic.md`: they were read in T3 Code's source at 0.1.14 and never run. All three files are in the ticket's design directory, beside this file (`spec.md`).

**Revised 2026-12-10 to the hive direction.** The person widened the goal and gave decisions H1 to H14. They are recorded with the person's words in `hive-direction.md`, beside this file, and cited here as "H N". Where a grill decision and an H decision differ, the H decision wins. The text before this revision is kept as `spec.2026-12-09.before-hive.md`.

Where this spec settles something the person was not asked, the line is marked **(spec decision)**. They are listed again under Further Notes so they can be overturned in one place.

## Problem Statement

I use Ticketry on more than one Mac. Today each Mac is an island. The board, the workflows, the documents and the running chats all live in one database and one set of folders on one machine. When I walk from my desk Mac to my laptop I find a different board, or none. To carry on I have to go back to the first Mac, or remember what I was doing and rebuild it by hand.

In my words: "I wanna be machine agnostic. I should be working on my mac and then should be able to continue on my laoptop and not even notice that I switched the machine."

I do not want a "home machine" that I have to keep awake or think about.

**The larger aim (2026-12-10).** Ticketry is to become "an agent orchestrator with a backlog": the place where a team's work is carried out, on any number of machines. It must fit one person with a few laptops and, eventually, a company where it also runs on a Mac mini that many people use. Its shape is a hive, not a hierarchy: "It is not a heirarchical organization with centeralized decision making with access controls. The shape of this software should inspire people to pick up any task and work on them, collaborate with other people already working on things."

This Story builds the part of that aim that lets machines and people share one board and work on its tickets together. What it leaves for later Stories is listed under Out of Scope.

## Solution

The Macs on a board share it. Each one is a peer: mine, a colleague's, or a shared Mac mini (H2). Every Mac holds a full copy and can change it at any time, including while the others are off. When the Macs can reach each other, their changes merge by fixed rules with no prompt. No Mac is special, nobody assigns work, and there are no permissions (H1).

The Macs reach each other through the T3 Code links between them. A T3 Code link to a Mac on the board is what lets another Mac join it (H3). Ticketry adds no pairing, no account and no network listener of its own.

A ticket can have several live chats at once, on one Mac or on several (H6). Starting a chat never ends another one (H14). Running work stays on the Mac that started it. From any other Mac I see that chat live and can type into it. One action, **Move**, brings a ticket's code and one of its chats to the Mac I am on. I can also start a chat on another Mac from the launch menu, when that Mac accepts launches from other machines (H5).

It arrives in four steps, each usable by itself (decision 35), plus one piece that needs none of them:

- **Alongside step 1: several chats on a ticket.** It changes a rule of the app on one Mac and needs no sync, so it can be built in parallel.

1. **Board sync.** Tickets, workspace setup, the people on the board, each person's preferences and where they were, documents and attachments.
2. **Live chats.** A chat running on another Mac is shown live and takes typing.
3. **Move.** Code through the git remote, and the conversation, in one action.
4. **The rest.** Launching on another Mac that accepts it, cloning a missing repository, and a Ticketry that keeps running with its window closed.

In steps 1 to 3 the Macs sync only while Ticketry is open on both. Step 4 lets Ticketry keep running after its window is closed. A separate, parked Story (CDN-3646) later splits Ticketry into a background server and an app, so that it also keeps running after Quit.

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
16. As a person, I want my keyboard shortcuts, default host and launch defaults to be the same on every Mac of mine, and the model list to be the same for everyone on the board, so that I set them once. (They are mine and not a colleague's: story 83.)
17. As a person, I want a ticket's key (for example CDN-3623) to be the same on every Mac and never change, so that I can refer to a ticket by its key.
18. As a person creating tickets on two Macs while they are apart, I want each to get a key at once and no two tickets ever to share a key, so that I never have to renumber.
19. As a person, I accept gaps and out-of-order keys, so that numbering never needs the other Mac.
19a. As a person who creates a great many tickets on one Mac while it is apart, I want creating a ticket never to be refused, and I accept a long, far-away key (for example CDN-103624) in that case, so that I can always add to the board.
20. As a person, I want folder locations, provider sign-ins and other facts about a machine to stay on that machine, so that one Mac's paths never break another.
21. As a person on a Mac that does not have a module's code, I want the board for that module to work anyway, so that I can plan without the repository.

### Changes made apart

22. As a person who edited different fields of one ticket on two Macs, I want both edits kept, so that nothing I typed is lost.
23. As a person who edited the same field on two Macs, I want the later edit to win without a prompt, so that I am never asked to settle a clash.
24. As a person, I want "later" to be right even when my Macs' clocks disagree a little, so that an edit I made after seeing the other Mac's edit always wins.
25. As a person who deleted a ticket on one Mac and edited it on the other, I want the ticket kept, so that an edit is never silently thrown away with its ticket.
26. As a person who moved a ticket to another state while apart, I want that move kept even if the other Mac's changes would have blocked it, so that my work is not undone by a rule that did not apply when I made the move.
27. As a person, I want each silent settlement to leave a line in the ticket's history saying what was settled and whose value, on which Mac, was replaced, so that I can see what happened.
28. As a person who reordered a list on two Macs, I want one whole order to win, so that I never see a scrambled mix of the two.
29. As a person, I want an automatic launch caused by a state move to happen once, on the Mac where I made the move, so that two Macs never start two agents for one move.
30. As a person, I want a ticket with live chats on two Macs to show them all, so that no chat is ended by a merge.

### Where I was

31. As a person sitting down at another Mac of mine, I want it to open on the project, module, ticket and tab I last had open on any of my Macs, so that I continue without finding my place.
32. As a person, I want the Mac of mine that I touched last to set where I am, so that the answer is always "where I last was".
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
54. As a person, I want Move offered only when no chat on the ticket on the source Mac is in the middle of a turn, so that a turn is never cut off and the code is still when it is pushed.
55. As a person with uncommitted changes, I want Move to make a checkpoint commit on the ticket's own branch with a clear "sync checkpoint" message and push it, so that nothing uncommitted is left behind.
56. As a person, I want ignored files such as `.env` left where they are, so that secrets do not travel.
57. As a person, I want code to travel only through the git remote, so that my Macs never exchange code directly.
58. As a person whose two Macs both changed the ticket's worktree, I want Move to stop before changing anything on either Mac and say so, so that nothing is overwritten.
59. As a person stopped by that, I want an offer to launch an agent to resolve the conflict, so that I have a way forward in one click.
60. As a person moving to a Mac that has the module folder but no worktree for the ticket, I want Move to create the worktree from the pushed branch, so that I do not prepare anything by hand.
61. As a person moving to a Mac that lacks the module folder, I want to be asked to clone or choose a folder first, so that Move can then finish.
62. As a person, I want Move refused with a plain reason when the module has no git remote, I cannot push, or the other Mac is unreachable, so that I know why it is unavailable.
63. As a person, I want Move to start a fresh chat in the verified destination worktree with a link to the readable original. I want each chat in its own tab and the ticket's other chats to stay where they are.
64. As a person, I want a failed Move to leave the chat running where it was, so that a failure costs me nothing.

### Launching on another Mac

65. As a person, I want new runs to start on the Mac I am on unless I pick another, so that the default is never a surprise.
66. As a person, I want another Mac to be selectable in the launch menu only while it is reachable, has the Module folder and accepts launches from other machines. An unavailable Mac stays visible with the reason.
67. As a person, I want a run on another Mac to use that Mac's Ticketry, provider sign-ins and folders, so that it behaves like a run I started there.
68. As a person, I want a state move that must first end the ticket's workflow chat on another Mac to be refused while that Mac is unreachable, so that a state's chat is never left running beside its replacement.
69. As a person on a Mac without a module's repository, I want to clone it from the remote the other Mac uses, so that I can run work here.

### Window closed

70. As a person, I want a Mac that shares the board to keep syncing after I close its window, and to keep accepting launches if I switched that on, so that the Mac I left behind stays current.
71. As a person, I want one Settings switch, "Keep Ticketry running in the background", off by default and turned on when I share the board, so that Ticketry runs in the background only when I asked for it.
72. As a person, I want Ticketry to start hidden when I log in while that switch is on, so that a Mac I restarted is back on the board without my opening anything.
73. As a person, I want Quit to really quit, so that I can stop it, and other Macs then show this Mac as unreachable.
74. As a person, I want Ticketry to stay in the Dock while it has no window, and clicking it to bring the window back, so that I can see it is running without anything new in the menu bar.

### Safety and proof

75. As a person, I want Ticketry's sync port to be reachable only from this Mac and to accept only a Ticketry that proves it came through a T3 Code link to this Mac, so that another program on my Mac cannot read or change the board.
76. As a person, I want the T3 Code path proven on the T3 Code versions my Macs actually run before the rest is built on it, so that the build does not rest on a reading of source code.
77. As a person, I want a private-network connection used if T3 Code turns out not to carry the traffic, so that the story still lands.
78. As a developer, I want every database table classified as synced, per Mac or mixed, with a test that fails on an unclassified table, so that a new table cannot leak machine facts or be forgotten.
79. As a developer, I want tests that run two complete boards in one process, so that every merge rule is checked without two machines.

### Several people on one board

80. As a person on a board with other people, I want each Mac on the board to carry the name of the person who uses it, chosen when it joins, so that I can see who did what.
81. As a person with several Macs, I want to say that a Mac I am joining is mine by picking my name, so that my Macs count as one person.
82. As a person on a board with other people, I want history lines, runs and chats to name the person as well as the Mac, so that I know whom to ask.
83. As a person on a board with other people, I want my keyboard shortcuts, my launch defaults and the place I was to be mine, so that a colleague's open tabs never replace mine.
84. As a person, I want no sign-in, roles or permissions in Ticketry, so that anyone on the board can pick up or change anything without waiting for someone (H1).
85. As a person, I want a Mac to be able to join only through a T3 Code link to a Mac already on the board, so that who is on the board is decided in T3 Code and nowhere else (H3).
86. As the person at a Mac, I want a switch on that Mac, "Accept launches from other machines", so that I decide whether others can start work on it (H5).
87. As a person launching on another Mac, I want a request it refuses to say why, so that I am not left guessing.

### Several chats on a ticket

88. As a person, I want to start a chat on a ticket that already has a live chat and have both run, so that I can pick up a ticket a colleague or an agent is already on (H6).
89. As a person, I want starting a chat never to end another chat, so that picking a ticket up never destroys someone's work in progress (H14).
90. As a person, I want every chat on a ticket to be a full ticket chat, with the ticket's tools, prompt and worktree, so that none of them is a lesser side chat (H6).
91. As a person, I want a state move to end or continue only the ticket's workflow chat and to leave the chats people added running, so that the workflow stays predictable (H9, H13).
92. As a person, I want moving a ticket into any closed state to end all of its chats on every Mac, so that finished work stops (H11).
93. As a person, I want all chats on a ticket on one Mac to work in the ticket's one worktree, so that they build on each other's changes (H10).
94. As a person, I want each chat on a ticket to have its own tab that says who started it and which Mac it runs on, so that I can tell them apart and join one.

## Implementation Decisions

### Words

New terms for the glossary. They are added to the Studio and Rust context files when the first step lands.

- **Shared board:** the one board that several Macs hold in full and sync.
- **Board Mac:** one Ticketry data directory taking part in a shared board. It has a stable identity made when sharing is first switched on, a name, the Person it belongs to, and the environment identity of its T3 Code. The glossary's "Membership" already means which work items belong to a collection, so the set of Board Macs is never called membership.
- **Person:** a name and an identity on the shared board, and nothing else. It is not an account and carries no permission. Each Board Mac belongs to one Person.
- **Workflow chat:** the one run on a ticket that state moves act on (H13). **Added chat:** any other run on the ticket. Both are full ticket runs.
- **Sync link:** the connection between two Board Macs' Ticketry processes.
- **Move:** the action of decisions 32 to 34. It is never called a handoff. A Handoff edge and a Handoff note keep their meanings.
- **Resume point:** the synced record of where the person last was.
- **Number reserve:** the ticket numbers a Board Mac owns and may give out.
- "One live agent" stops being a rule and a term (H6).
- **Board server:** not part of this Story. It names the background program of the parked Story CDN-3646, which splits Ticketry into a server and an app.

"Module folder" keeps its meaning: a per-Mac link from a module to a local path. It stays in local settings and never syncs (the existing decision record on profile-scoped module folders stands).

### Dependencies on work already ticketed

- CDN-3617 (more than one chat environment connected at once), CDN-3618 (chat devices in Settings), CDN-3619 (device choice at launch) and CDN-3620 (show which device a chat runs on) are in Implement. Steps 2 and 4 build on them and do not re-specify them. Board sync (step 1) does not depend on them.
- CDN-3619's launch request gains a device. This story adds Board Macs to the devices it can name. The [local chat device interaction](chat-device-interaction.md) records the Settings and launch states used by this Story.

### Rules from earlier plans that this story changes

- The attached-server rule that Ticketry contacts a chat server only at a loopback address is narrowed, not removed. Ticketry may also contact another Mac's T3 Code, only at the addresses its own T3 Code returned for a linked environment, and only after that server's descriptor reports the expected environment identity. The rule that credentials are sent only after the environment identity matches stands.
- The non-goal "an attached server on another machine" and the device-choice note "linked environments on other machines are not offered" are withdrawn for My T3 Code mode.
- The rules that Ticketry never starts, stops or signals the person's T3 Code, never changes its server-wide settings and never uses its data folder or its ports in tests all stand.
- The T3 Code version pin covers the built-in chat host only. In My T3 Code mode the version is whatever each Mac's T3 Code has updated to, and the two can differ.
- The built-in chat host gets none of this (decision 19).
- **The decision record "One live agent per work item, decided by the transition edge" (ADR 0013) is replaced (H6).** The edge still decides, but only for the Workflow chat. See "Chats on a ticket". A new decision record is written in the same change that builds it.
- **Grill decision 3 is narrowed.** "No accounts or permissions" stands (H1). "The person's own devices only" does not: other people's Macs join as peers (H2).

### First, two runtime proofs

[Proof 1](proof-1-results.md) passed the two-way transport check on the person's two Macs with Full-access links and records the open installed checks. [Proof 2](proof-2-results.md) used checked standalone T3 releases. It led to the approved fresh-chat Move, which ran on both Macs. The standalone T3 conversation-transfer experiment on the installed apps is optional research. Ticketry's linked fresh-chat Move is the acceptance path.

**Proof 1, before step 1's connection work.** On the T3 Code versions installed on both of the person's Macs, show that a program that is not T3 Code's own client can: ask its own T3 Code for a client pairing to a linked environment; redeem that at the other Mac's T3 Code; and open the preview tunnel to a loopback port there, in both directions, for a long-lived two-way connection. The proof records:

- whether redemption needs DPoP;
- whether the minted session carries the terminal permission the tunnel needs when Ticketry's own sign-in does not hold it;
- whether the person's existing link (reported as access "auto") qualifies, or a full-access link is needed in each direction;
- how the connection behaves when idle under T3 Connect;
- whether a link between two different people's T3 Code behaves the same as a link between one person's Macs, in particular when the two use different T3 Connect accounts or none. In the source a link is made with a pairing code and no account; this was never run. H3 rests on it;
- how a listener can check, with its own T3 Code, that a dialler holds a valid session there (the proof of origin under "The connection");
- whether an embedded chat view on this Mac can sign in to the other Mac's T3 Code with such a credential and load a thread page from its address, which is not a loopback address. The installed walkthrough recorded an embedded remote chat with a completed turn on its owning Mac.

If Proof 1 fails, decision 18's alternative applies: a private-network connection (same network or Tailscale). The sync link is written against a plain two-way byte stream, so the alternative replaces only the part that dials. Everything else in this spec is unchanged. That alternative needs its own listener and pairing and therefore its own short specification before it is built.

**Proof 2, before step 3.** Show how T3 Code's own thread move behaves when the code is already on the destination: whether it can land a conversation in a worktree that already exists there, what it does when its git bundle would be empty, and whether a second acceptance is asked for on the destination. Step 3's conversation part is chosen from the result (see Move).

### What each step carries

| Step | Carries |
| --- | --- |
| Before step 1 | Proof 1. |
| Alongside step 1 | Several chats on a ticket: the Workflow chat mark, starting a chat that ends nothing, state moves acting on the Workflow chat only, closed states ending every chat. One Mac only; needs no sync. |
| 1. Board sync | The table classification, change capture, stamps, merge and the applier. Ticket numbers. Ticket history. Board Macs and People with join, leave and remove. The listener, the dialler, proof of origin and the readiness check. The Settings section and the footer notices. Preferences and the Resume point. Documents and attachments. The run index with last known liveness, so a run on another Mac is listed with its Mac, its person and status, and a state move can find a ticket's Workflow chat on another Mac. |
| 2. Live chats | The chat view's session on another Mac's T3 Code. Pushed Run liveness from another Mac. The version message. |
| Before step 3 | Proof 2. |
| 3. Move | The switch that accepts or refuses work sent from other machines, which "Send to" obeys. The worktree index and the per-module folder and remote facts. Fetch and fast-forward. Move itself. Clone, only where Move asks for it on the Mac the person is at. |
| 4. The rest | Launch on another Mac, which obeys the same switch. Clone from the launch flow. Running with the window closed. |

In steps 1 to 3, a replacing or handoff move whose Workflow chat is on another Mac is refused with the reason that the chat runs on that Mac. Asking the other Mac to end or continue it arrives with step 4's requests. A move into a closed state is never refused for this (see "Chats on a ticket").

### Classifying the data

Every table and every column is classified as one of three kinds. A test fails when a table or column has no classification.

- **Synced:** board data. Projects, states, issue types and their transitions, labels, ticket labels, blockers, tickets, module presentation order, sprints and their goals and suggestions, launch bindings, the provider and model catalogue, People, synced settings, attachment records, the document index, ticket history, Board Macs, number reserves, the Resume point.
- **Synced, and belonging to a Person:** a kind of synced data, not a fourth kind. Keyboard binding overrides, launch defaults including the default host, provider activation, and the Resume point. Every Mac holds every Person's rows; a Mac reads and writes only the rows of the Person it belongs to. **(spec decision)**
- **Per Mac:** the switch that accepts launches from other machines, terminal sessions, viewer leases, launch and cleanup effects, workspace operations, merge turns, launch material, stage-pipeline runs, chat-host journals and run servers, launch-policy decisions, the status feed's own log, migration ledgers, Module folders.
- **Mixed:** a synced row with per-Mac columns. Agent runs (the run index below), worktrees, the document index's root folder, an attachment's file location, a module's hidden-tab flag.

A row that is hidden per window or per profile stays per Mac. Provider activation follows the Person and syncs; provider sign-ins stay per Mac (decision 8), on a shared machine too (H3). The global MCP setup choice stays per Mac.

### Capturing and merging changes

- **Capture happens in the database transaction of the write, for every write path.** There are two write paths today (authored commands that own their transaction, and restricted model mutations) plus a few writes that skip both, such as attachments, blockers and tab order. Capture is therefore defined per table from the classification, not hand-written per command. **(spec decision)** The mechanism is database triggers generated from the classification; the first sync ticket confirms it on the two-backend test seam before anything else builds on it. That confirmation must show three things: every write path is captured, including the writes that skip the seam; the clock a test sets reaches the stamp; and a change applied from another Mac is not captured again as a local change. If it does not hold, capture moves into the two write paths and the stray writes are brought onto them.
- **Each synced field carries a stamp.** A stamp is a hybrid logical clock value plus the Board Mac's identity. Its wall-clock part comes from one clock source per backend that a test can set. A Mac's clock moves past any stamp it receives, so an edit made after seeing another edit always wins, whatever the two wall clocks say. For two edits made truly apart, the higher stamp wins and equal stamps are settled by Board Mac identity. A Mac whose wall clock is far ahead can win a clash it should have lost; that is accepted.
- **Who.** Each change also records the Person of the Board Mac that made it. It is a name for history and for the screen. Nothing is ever checked against it (H1).
- **The change log is its own durable record.** The status feed's log is not used for sync: it is compacted after thirty days and some writes publish no fact to it. Each Mac remembers, per other Mac, how far that Mac has acknowledged, and keeps what an absent Mac still needs.
- **Applying a received change is an internal model operation below the public write seam.** It writes the winning field values directly, because decision 12 requires that a change made apart is kept even when this Mac's rules would refuse it. This is a recorded deviation from "one model-shaped write seam", with its evidence and a test that stops it spreading: only the sync applier may use it.
- **An applied change is announced like a local one.** The applier appends the ordinary status-feed facts so Studio refreshes through the path it already has. Families that publish no fact today (blockers, attachments) gain one.
- **Revisions stay local.** The per-project work-item revision and the per-issue-type workflow revision are this Mac's stale-write guards. They are not synced; an applied change takes a fresh local revision.
- **Identity.** Rows identified today by a local auto-increment number (ticket labels, blockers, issue-type transitions, launch bindings, model reasoning links) get a board-wide identity: the natural pair for pure link rows, a new stable identifier for the rest. Local numbers are never sent, and the public GraphQL that addresses a row by its local number keeps working on each Mac.
- **Deletes become tombstones** in the change log. A delete loses to an edit of the same row, or of anything beneath it, that the deleting Mac had not seen: the row is kept (decision 12). Stamps alone cannot tell "had not seen" from "earlier", so a tombstone records how far the deleting Mac had received each other Mac's changes when it deleted. A tombstone is kept until every Board Mac has acknowledged it and every pending join has completed or expired (seven days).
- **Order.** A fractional rank is a field like any other; equal ranks are ordered by identity, and a rebalance is ordinary field edits. Integer orders that are rewritten as a whole (states, issue types, sprint goals) take one stamp per reorder, so the later whole reorder wins; readers tolerate equal positions and break ties by identity.
- **History.** Ticketry has no general ticket history today, only the record of state moves. This story adds a small synced ticket history and shows it in the ticket's Details. Each silent settlement writes one line: what was settled, which value won, and whose value was replaced, by Person and Mac. Transition records sync into the same history.
- **State moves and launches.** A ticket's state is a field; the later move wins and both moves stay in history. A transition record carries the Board Mac and the Person that made it. Only that Mac judges it for automatic launch; every other Mac receives it already judged. What a move does to the ticket's chats is in the next section.

### Chats on a ticket

Decided by the person on 2026-12-10 (H6, H9 to H11, H13, H14). The rules cover a run on either host; nothing else is added for terminal runs.

- **Several at once (H6).** A ticket may have any number of live runs, on one Mac or on several. Each is a full ticket run with its own run row, per-run MCP server, watcher and tab.
- **Starting never ends (H14).** A start by a person (Run item, Run now, the launch menu, the MCP `run_now` tool) adds a run and ends nothing. Run now no longer replaces. A run is ended only by its own End action, by a state move (the Workflow chat) or by a closed state.
- **The Workflow chat (H13).** Each run records, when it is launched, whether it is the ticket's Workflow chat. A run started by a state move, by auto-start or by a Graph Run is one. A person's start is an Added chat when this Mac knows of a live Workflow chat or an active or held Stage Pipeline that owns future Workflow work. Otherwise the person's start becomes the Workflow chat. The mark never changes afterwards. See [ADR 0016](../../../studio/docs/adr/0016-several-chats-on-one-ticket.md).
- **State moves (H9).** When the destination has Auto-start enabled, the transition edge selects how to deliver its prompt. A handoff edge continues the Workflow chat in its own session. A replacing edge ends it and waits for confirmed cleanup before starting the new Workflow chat. With Auto-start off, the move delivers no prompt. Added chats are left alone.
- **Two Workflow chats.** Two Macs that are apart can each start one, and both keep running; the person accepted this (H8). **(spec decision)** A replacing edge then ends every live Workflow chat on the ticket. A handoff edge continues the one on the Mac that made the move, or the most recently started one when that Mac has none, and leaves the others running.
- **Closed states (H11).** A move into any state of a closed group ends every live task-scope run on the ticket, Workflow and Added, on every Mac. Task shells keep running. **(spec decision)** The move is never refused or held for this. Each Mac ends the runs it owns when it makes or receives the move, and a Mac that is away does so when it catches up. A refused agent start on a closed ticket explains that the ticket must move to an open state first.
- **A Workflow chat on another Mac.** The run index carries the mark. A replacing or handoff move whose Workflow chat is on another Mac asks that Mac to end or continue it, and is refused the way a missing chat host is refused today when that Mac is unreachable. **(spec decision)** Asking another Mac to act arrives in step 4; until then such a move is refused with a message naming the Mac. These requests are not launches, and the switch that accepts launches never refuses them.

- **One worktree (H10).** All runs on a ticket on one Mac work in the ticket's one worktree and branch. Two of them can edit the same files at once; the person chose this over a worktree per chat.
- **On screen.** Each run has its own tab, which names the Person who started it and its Mac. How the Stories row shows a ticket with several live runs is settled in the interaction-design review of the ticket that builds it.
- **Where the old rule lives today.** Found by search, not all read: ADR 0013; the feature-map entries for agent lifecycle and status and for dependency graph runs; the ending of a work item's live runs before a next agent starts (`end_live_runs`); Graph Run launch claims and retries; the MCP `run_now` tool; Studio's Run now. The ticket that builds this section replaces the decision record and settles what each existing refusal (`previous_agent_not_ended`, `previous_run_unconfirmed`, `chat_host_unavailable`) becomes.

### Ticket numbers

- A project's numbers are owned in ranges. A Board Mac gives out only numbers it owns, so no agreement among all Macs is ever needed.
- At first join the joining Mac receives a range from the Mac it joins. While connected, a Mac that has used half of its reserve asks any reachable Mac for more. **(spec decision)** A reserve is 200 numbers per project per Mac.
- One Mac holds the unassigned remainder of each project's ordinary numbers below the overflow threshold. Any active Board Mac can receive that remainder through an explicit ownership transfer.
- **Creating a ticket is never refused** (the person's answer, 2026-12-09). Each Board Mac also owns one overflow band: a range of numbers far above the ordinary ones that only it may use, in every project, present and future. A Mac that uses its whole reserve for a project while no other Mac is reachable continues in its overflow band. Such keys are long and far from the others (for example CDN-103624), and the person accepted that. Overflow bands are handed out at join by the same ownership rule as ranges, so no two Macs can hold the same one. A band has no end, so it cannot run out: above a fixed threshold each Mac owns every number that matches its own slot. **(spec decision)** The threshold is 100,000. Ordinary numbering stops below the threshold and, in a project that ever gets there, continues in each Mac's band. A Mac goes back to ordinary numbers as soon as it receives a new reserve.
- Shared-board issuance follows the Mac's owned ranges and their cursors, even when only one Mac remains. It uses an owned ordinary remainder when needed and falls back to the Mac's own overflow band. The highest number visible on a copy cannot establish shared number authority.
- **CDN-3678.** A lost Mac may have issued keys while disconnected that no surviving Mac has seen. Removing it retires the ordinary ranges, any unassigned remainder, and the overflow band still owned by that Mac. The remaining Macs keep their existing authority. Gaps are acceptable under decision 13 and stories 17–19a because keys must stay unique and immutable and creation must work while disconnected.

### Joining, leaving and versions

- Switching sharing on is per Mac (decision 15). A Mac that has it off has no sync listener at all.
- **The first Mac.** Switching sharing on, on a Mac that joins nobody, makes that Mac's board the shared board. It gets its Board Mac identity, starts stamping changes from that moment, owns every project's ordinary numbers and the first overflow slot, and opens the listener. Nothing else changes for the person. Sharing must be on, on the Mac being joined, before another Mac can join it.
- **Person.** When sharing is switched on, on the first Mac or at a join, the person says whom this Mac belongs to: a Person already on the board, or a new name. A shared machine gets a Person of its own, for example "Office Mac mini". There is no sign-in and nothing checks the choice. **(spec decision)**
- **Who may join (H3, H4).** Any Mac that holds a qualifying T3 Code link with a Mac on the board can join it. There is no other approval, and no Mac or Person can refuse another. Between colleagues the link that sync needs gives each side the other's whole T3 Code; the person accepted that for now: "We just drive this through t3 code for now."
- **Join.** The person, on the joining Mac, picks a Mac and confirms. Both must be reachable. The joining Mac must have no live agent. Its whole database is copied to a backup file in its data directory and the location is shown. Its synced tables are replaced by a snapshot of the other board; its per-Mac rows that pointed at its old board are dropped (they remain in the backup). Module folders are then chosen again for the joined board's modules.
- **Leave.** Switching sharing off stops syncing and keeps a separate local copy. That copy continues from its own ordinary high-water mark, with overflow available when ordinary numbers run out. With a connected peer, the departing Mac commits a receipt for the unused suffixes of its ordinary ranges and any ordinary remainder it owns before sending them to that one authenticated peer. The peer can use the certified surplus after accepting the receipt. A retry uses the same receipt and recipient.
- **Remove.** From any other Mac on the board, a person removes a Mac that will not return. Removal revokes its membership and retires the number authority it still owns. Tombstones stop waiting for it once every remaining Mac has learned of the removal.
- **Version.** There is no single schema version today. Two Macs sync only when their sync format version and their ordered set of applied migrations are equal. Otherwise sync pauses, and the notice names the Mac with the older Ticketry (decision 16). It resumes by itself when they match.

### The connection

- **Listener.** A Board Mac opens one TCP listener bound to loopback only, chosen from a short fixed list of ports that avoids T3 Code's. It exists only while sharing is on.
- **Dialling.** Ticketry asks its own T3 Code for a client pairing to the other Mac's environment, redeems it at the other Mac's T3 Code, and opens the preview tunnel to the other Ticketry's listener. Each pair of Macs keeps one sync link with keepalives. Either side may dial.
- **Proof of origin (decision 21).** Nothing is accepted before the dialler proves it holds a valid session on the listening Mac's T3 Code, which the listener checks with its own T3 Code. At first join both sides then store a pair key, and every later connection needs it from both sides. The exact proof is fixed by Proof 1. The earlier "no security work for now" answer does not apply here. This proof is also the only check on who is on the board (H3).
- **Readiness.** Ticketry reads, and never changes, what its own T3 Code reports: My T3 Code mode, Linked environments, the link and its access in each direction, the preview tunnel, and the permissions on its own sign-in. A sign-in that lacks a needed permission is fixed by connecting again with a new pairing link. Settings shows what is missing per Mac.
- **Secrets** stay in private files in the data directory beside the attached-server record and are never reachable through GraphQL.
- **Status.** Per-Mac reachability is its own status and never becomes Studio's service health, like chat-host status today. Studio's footer gains a notice area, shown only for: a Mac unreachable, sync paused for version, and the link not qualifying.

### Public surface

- Studio reads the Board Mac roster and Person relationship through generated GraphQL. People have a generated read and an identity-scoped `update_person` rename. The desktop sharing status supplies live reachability and link readiness. [Studio roster query](../../../studio/src/features/board-sharing/operations/boardSharing.graphql)
- Join (`desktop_board_join`, with `desktop_board_join_preview`) authenticates a linked Mac, enrolls the pair, and replaces the local board from a verified snapshot after backup. Move (`desktop_move_board_chat`, with `desktop_board_chat_move_targets`) coordinates checkout transfer, destination chat launch, and source settlement across enrolled Macs. Both are named desktop domain operations because these authenticated cross-Mac workflows require local authority beyond model CRUD. Credentials, pair keys, and pairing stay native. [Desktop invoke handler](../../../studio/src-tauri/crates/app/ticketry-desktop/src/desktop/run.rs)
- Leave (`leave_shared_board`) keeps the local copy and revokes shared authority. Its desktop wrapper, `desktop_leave_board`, handles delivery and retry of unused numbers over the authenticated link. Remove (`remove_board_mac`) revokes the selected Mac and releases its peer obligations through GraphQL. Both GraphQL operations are recorded with their reasons in the [Work Management operation registry](../../../studio/src-tauri/crates/worktracking/ticketry-work-management/src/work_management/graphql/operation_registry.rs).
- The [desktop shell contract](../../../studio/src/test/desktopShellContract.test.ts) checks the invoke handler, build manifest, and local webview permissions. The [shipping schema contract](../../../studio/src-tauri/tests/graphql_mutation_surface.rs) checks generated roster reads, exact Board membership mutations, and the absence of Join, Move, and pairing credentials. The [GraphQL surface suite](../../../studio/e2e/graphql-mutation-surface.spec.ts) pins the full mutation set.
- No MCP tool is added. An agent keeps using the Ticketry of the Mac it runs on (decision 26).

### Preferences and where I was

- **Board-wide:** workspace setup (decision 7) and the provider and model catalogue. They are the same for everyone on the board.
- **A Person's (spec decision):** keyboard binding overrides, launch defaults including the default host, and provider activation. They are the same on every Mac of that Person and never replace another Person's. A Binding override was "host-level"; it becomes the Person's, and the glossary entry changes. Decision 7 listed preferences as board data when the board had one person; with several, last-edit-wins would let one person's settings replace another's.
- Appearance has no stored setting today, so there is nothing to sync. If one is added it is synced.
- **Resume point.** Today the open module, the selected ticket per module and the workspace target live in the browser's local storage, and the open project is not stored at all. This story adds a synced Resume point for each Person: open project, open module, selected ticket per module, and each ticket's active tab. The last of that Person's Macs touched sets it (decision 10).
- **(spec decision)** The value syncs live, and a Mac adopts it when Ticketry starts or its window becomes active after another Mac of the same Person set a later one. A window in the background does not move.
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

- **Run index.** A run is owned and written by one Board Mac. Other Macs hold a read-only copy of: identity, ticket, host kind, provider, model, Launch state, the T3 environment and thread, the owning Mac, the Person who started it, whether it is the Workflow chat, and last known liveness. Local facts (working folder, tmux session, provider session) are never sent.
- **Only the owner acts on a run.** Ending, recovery, reconciliation, cleanup, the chat watcher and the lost-run checks on a Mac act only on runs that Mac owns. A copy of another Mac's run is never ended, marked lost or cleaned up here, whatever this Mac can or cannot see of its terminal or thread. The two-backend seam has a test for this: restart one backend while the other owns a live run, and the run stays live on both.
- **Run liveness** from another Mac is pushed over the sync link into the status feed's existing path, so it stays a pushed value with one holding. While the owning Mac is unreachable the last value is shown as last known. See [Run presence interaction](remote-run-interaction.md).
- **Worktree index.** The board records, per Board Mac, which tickets have a worktree, its branch and head, and whether it was made by Ticketry or adopted from T3 Code. Paths stay per Mac. The board also records, per module and Mac, whether a Module folder exists and the repository's remote address, without the path. See [Workspace presence](workspace-presence.md).
- **Live chat.** A chat tab for a run on another Mac holds its own client session on that Mac's T3 Code, obtained through the person's own T3 Code, and loads that server's chat page for the thread. That is what makes it typeable; through this Mac's server alone it would be read-only. Each environment keeps its own web data store, as CDN-3617 requires. The page's start-up script is tied to a T3 Code version, so a version this Ticketry does not support shows the plain message and the "Open in T3 Code" offer. See [Remote chat compatibility](remote-chat-version-interaction.md).
- **Terminal runs** get the owning Mac and status in the index and nothing else (decision 5).

### Move

- Move carries the ticket's code and one chat: the one whose tab the action is used on. The ticket's other runs stay on their Macs.
- Offered on a chat run when no run on the ticket on the source Mac is mid-turn (they share one worktree, H10), both Macs are reachable, the module has a git remote and the source can push. "Send to" also needs the destination to accept launches from other machines (H5). Otherwise it is shown unavailable with the reason.
- Order of work, so that "stop, change nothing" is true:
  1. The destination reports its state for the ticket: Module folder present, worktree present, branch head, uncommitted changes.
  2. If the destination has uncommitted changes, or commits the source does not have, Move stops here. Nothing has changed on either Mac. The message says so and offers to launch a chat run on this Mac to resolve it, with a prompt that names both sides.
  3. The source makes the checkpoint commit if needed and pushes the ticket's branch.
  4. The destination fetches and fast-forwards its worktree, or creates the worktree from the pushed branch. If the Module folder is missing and the person is at the destination, it first asks to clone or choose a folder. "Send to" is offered only when the destination already has the Module folder.
  5. The destination verifies the tracked worktree, attaches ticket tools and starts a fresh chat. Its first message links to the original chat.
  6. The source's run ends with the reason "moved" after the destination confirms its start. The earlier chat stays readable in its own tab. The destination records which run it continues and keeps that run's Workflow or Added mark.
- **The conversation part:** The person approved the linked fresh-chat fallback on 2026-12-10. Proof 2 showed that T3 Code 0.1.15 starts a destination turn during import before Ticketry can attach the verified checkout and ticket tools.
- A confirmed failure before the destination starts leaves the source run live. If the answer is lost, Retry checks the same operation. Steps 3 and 4 are safe to repeat.
- Ticketry gains fetch, fast-forward and clone, through the one approved way it talks to git today. See [Move code](move-code.md).

### Launching on another Mac

- The asking Mac sends a launch request over the sync link. The Mac that will run the agent performs the ordinary launch itself, so the run row, the per-run MCP server and the watcher are local to it and nothing crosses machines for MCP.
- The request names the Person who asked. The run records that Person, and the receiving Mac resolves launch defaults as that Person's. See [Destination launch requests](remote-launch-request.md).
- A state move can ask the owning Mac to end or continue its Workflow chat. See [Remote Workflow chat requests](remote-workflow-requests.md) for the receiving operation and integration status.
- A Mac is offered only while reachable, holding the Module folder (decision 25) and accepting launches. The default stays the Mac the person is on.
- **Accepting launches (H5).** Each Mac has a switch, "Accept launches from other machines". It is per Mac, only that Mac can change it, and it never syncs as Board data. The Mac reports its value with reachability. The receiving Mac checks the current setting before starting work and refuses a stale request with the reason. It covers launch requests and "Send to". It never refuses a request to end or continue a chat. It is a courtesy between peers and not a protection: a Mac that holds the full-access T3 Code link can start threads in T3 Code directly (H4).
- **Launch entry points.** The stage-aware Run item menu also offers eligible peer Macs when the action reads Add chat. This Mac stays the default. An unavailable peer remains visible with the reason, and Board Mac ID suffixes distinguish peers with the same name. Run now, Run subtree and Serial execute on this Mac. The Run now button and shortcut share the local folder chooser.
- **(spec decision)** The switch is off by default, and the confirmation for switching sharing on or joining offers it. Before this revision a sharing Mac always accepted launches. See [Remote launch consent](remote-launch-consent-interaction.md).
- A refusal carries a reason a program can read: not accepting launches, no Module folder, no usable provider sign-in.
- Clone always happens on the Mac the person is at, into a folder they choose, from the remote recorded on the board.

### Window closed

The person's answers, 2026-12-09. They first chose a separate background program over one hidden process, then parked that program as its own Story (CDN-3646) because it needs a full grill and review and is not on this Story's critical path. This Story builds an interim, and the person accepted that the parked Story will replace it.

- **One process, no second program.** The one Ticketry process stays alive with no window. The database keeps exactly one owner and the data-directory lock is unchanged.
- **One switch.** Settings has "Keep Ticketry running in the background", off by default. Switching board sharing on turns it on, and says so in the confirmation. With it off, Ticketry behaves as today.
- **With the switch on:** closing the window keeps Ticketry running, and Ticketry starts hidden at login. Quit really quits; other Macs then show this Mac as unreachable.
- **Presence.** Ticketry stays in the Dock with no window, and clicking the icon reopens the window. There is no menu-bar item.
- **It is the whole Ticketry.** With no window it still takes agent ticket moves over MCP, runs workflow auto-start, watches chats, ingests hooks, syncs, and accepts launches from another Mac when its switch allows. There is no reduced mode.
- Development builds and launches with a data-directory override never install a login item, the same rule the global MCP registration follows.
- An app update restarts the windowless process.
- **Written to move.** Sync, merge, the applier, the listener and the launch-request handler live in crates below the app tier and never depend on a window, so that the parked Story can change their host without changing them.

### Feature map and structure

- New feature-map entry and browser suite for board sharing. Entries that change: Settings, shell layout and footer, startup and service health, ticket details, descriptions and documents, module folders and trust, agent launch, agent chat, ticket chat runs, agent lifecycle and status, dependency graph runs, ticket workspace tabs, worktrees and changes.
- New Rust code is a new crate in the worktracking tier for change capture, merge and the applier, and a new crate in the execution tier for the sync link and its T3 Code dialler. The chat-host crate gains only the T3 Code calls it lacks. None of it depends on a window. New Studio code is a new feature folder for board sharing.

## Testing Decisions

A good test here acts only through what a person or another Mac can observe: public GraphQL, the status feed, files on disk, git state and the screen. It never reads stamps, the change log or the applier directly, so the merge mechanism can be replaced without rewriting tests.

The person confirmed these seams on 2026-12-09.

**One new seam: two Macs in one test.**

- Two complete Ticketry backends in one Rust test, each with its own temporary data directory and database, joined by a sync link.
- Tests act on each backend through public GraphQL and then check that both boards agree.
- The sync link is a plain byte stream, so the same suite runs over an in-memory pipe and over the fake T3 Code tunnel. Each backend's clock is set by the test.
- It covers every board rule: per-field merge, clock skew, delete against edit, state moves made apart, single judging of automatic launch, whole-order reorders, ticket numbers with reserve refill and the overflow band, history lines, join with backup, leave and remove, version pause and resume, catching up after a long absence, documents and attachments including a Mac with no Module folder, the Resume point, and the classification test. It also covers two People: each Person's preferences and Resume point stay theirs, history names the Person, a Workflow chat on the other Mac is found by a state move, a closed state ends the runs of a Mac that was away when it catches up, and a launch is refused by a Mac that does not accept it.
- Prior art: the full-stack tests that initialise the whole backend over a temporary data directory and call the GraphQL API, including the test that concurrent creates share one sequence. Nothing runs two databases in one test today.

**Existing seams, reused.**

- **The agent-execution integration tests** that hold the one-live-agent rule today (replacement, handoff, Run now, Graph Run retries). They are rewritten to the rules in "Chats on a ticket" on one Mac: a start adds a run, a move acts on the Workflow chat only, a closed state ends every run.
- **The fake T3 Code server** in the chat-host tests, two of them, with client pairing, token redemption and the tunnel route added. Used for the connection, proof of origin, readiness checks, live chat sessions, launch on another Mac, and the T3 Code side of Move. Prior art: the attached-launch tests (a server found again on another port), the attached-host test that no credential goes to another environment, and the chat fixture.
- **Real temporary git repositories** sharing one bare remote, for Move's code part: checkpoint, push, fast-forward, new worktree, and the both-sides-changed stop that changes nothing. Prior art: the worktree creation tests, which state that nothing simulates git.
- **Browser feature suites**, with the other Mac's state supplied at the network boundary the way hosted chats are today. Used for the Settings list and what-is-missing messages, the join confirmation, the footer notices, ticket history lines, the person and device shown on a run, several chat tabs on one ticket, the launch menu with the accept-launches switch, and the Move action with its refusal reasons. The interaction-design review is run for each of these screens.

**Window closed (step 4).**

- The two-Mac seam already runs backends with no window, so sync and launch requests need no new test for this.
- The switch, and that board sharing turns it on, are covered by the Settings browser suite.
- Close keeps running, hidden start at login, Dock reopen, Quit and the update restart are on the manual checklist. Prior art for what can be automated: the desktop lifecycle tests and the concurrent-instances smoke script.

**The real T3 Code path.**

- A written two-Mac checklist, run by hand on the person's Macs at the end of each delivery step, starting with Proof 1.
- An opt-in live test that links two scratch T3 Code servers on scratch ports with scratch data folders, never run by default. Prior art: the opt-in live sidecar tests. It is dropped if T3 Code's command line cannot link two servers without a prompt; that has not been checked.
- No automated test touches the person's T3 Code, its data folder or its ports.

**Acceptance evidence, December 11.** Use the physical pair with disposable profiles to establish join, sync, remote chat, Move, windowless operation and recovery from a peer outage. Use production-path tests through the existing seams for precise fault injection, including a reply lost after a destination start, overlapping state changes, divergent Git checkouts and protocol mismatches. The results identify the route and fixture used for each case. The user deferred signed installation, login and update verification. Keep those checks on the packaging checklist and retain the independent behavioural and login-registration test results.

**Reuse before writing code.**

1. Which existing module can do this? The status feed carries applied changes to Studio. The chat-host crate already signs in to T3 Code and speaks its protocol. The worktree code already commits and pushes. The document registry and watcher already track design-directory files. The footer, chat-host status and user notices already carry status to Studio.
2. What can be configuration or generated? The table classification drives change capture. Board Macs are read through generated GraphQL.
3. What is new? Stamps and merge, the applier, number reserves and overflow bands, the sync link and its dialler, ticket history, the Resume point, Move, and running with the window closed.

## Out of Scope

- Phones, Linux, Windows and cloud machines (decisions 1 and 2).
- Accounts, sign-in, roles and permissions (H1, H3). Other people are in scope, as peers.
- Using another machine's Ticketry as a client, without a Ticketry of one's own on the board (H2).
- Anything that assigns or places work: a scheduler, a queue, capacity per machine, priority, or a lock that stops two people picking up one ticket (H1, H8).
- Tickets whose work is not code and has no Module folder, and a modelled finished output for a ticket. Both belong to the larger aim and need their own Stories. Today a launch requires the module's local folder.
- A worktree per chat (H10).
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
- The Board server: splitting Ticketry into a background server and an app, so that it outlives Quit. Parked as its own Story, CDN-3646.
- Implementation tickets. They are written in the Tickets stage.

## Further Notes

**Spec decisions the person has not seen.** Each can be overturned without changing the rest.

1. Change capture by generated database triggers, confirmed first on the new test seam.
2. A reserve of 200 ticket numbers per project per Mac, and overflow bands that start at 100,000.
3. The Resume point is adopted when Ticketry starts or its window becomes active, not while a window is in the background.
4. A replaced document version is kept thirty days with no recovery screen; files over 50 MB do not sync.
5. A new, small ticket history, because none exists to hold decision 12's lines.
6. "Send to" needs the Module folder on the destination; clone happens only on the Mac the person is at.
7. In steps 1 to 3, a replacing or handoff move whose Workflow chat is on another Mac is refused; asking the other Mac to end or continue it arrives in step 4.
8. A Person is a name and an identity, chosen for a Mac when it starts sharing or joins, with no sign-in. A shared machine gets a Person of its own. The person was told the spec had no notion of a person but was not asked how to add one.
9. Keyboard shortcuts, launch defaults, provider activation and the Resume point belong to a Person. Workspace setup and the model catalogue stay board-wide.
10. "Accept launches from other machines" is off by default and offered when sharing is switched on. It also covers "Send to".
11. When two Workflow chats are live, a replacing edge ends all of them and a handoff edge continues one.
12. A move into a closed state is never held: each Mac ends its own runs on the ticket when it learns of the move.
13. Move is offered only when no run on the ticket on the source Mac is mid-turn, and it carries one chat.
14. A launch on another Mac uses the launch defaults of the Person who asked.

**Answered by the person on 2026-12-10.** H1 to H14, with their words, are in `hive-direction.md`. In short: a hive with no scheduler and no permissions; every Ticketry a peer; the T3 Code link decides who is on a board and whose sign-ins a shared machine uses; a per-machine switch for accepting launches; several real chats per ticket, with one Workflow chat that state moves act on; starting a chat never ends another; one shared worktree per ticket per Mac; every closed state ends a ticket's chats; two peers picking up one ticket while apart is accepted.

**Answered by the person during the Spec stage (2026-12-09).**

- Test seams: the one new two-Mac seam plus the three existing seams.
- The real T3 Code path: a manual two-Mac checklist plus an opt-in live test.
- Ticket numbers: creating a ticket is never refused; a far range per Mac is used when a reserve runs out.
- Window closed, first answer: a separate background program. I recommended one hidden Ticketry process as the smaller build; the person chose the separate program, and wrote: "I think the seperate program that owns the sync runs like a server similar to t3 code." and "The tauri app now splits with a backend front-end splot".
- Window closed, after a second interview the same day: the separate program is parked as its own Story (CDN-3646): "this needs a full review and grill of it's own and frankly may not be on the critical path for now. So a ticket with a lot of context should be good enough for now which we can park." This Story builds the interim hidden process instead, with its own Settings switch, Quit that really quits, and the Dock icon only. I recommended waiting for the parked Story rather than building an interim; the person chose the interim.

**Order.** Steps 1 to 3 sync only while the app is open on both Macs. Step 4 extends that to a closed window. Only the parked Story (CDN-3646) extends it past Quit.

**Risks.**

- The installed checklist still covers loss and recovery of the T3 link, native background operation, and the remaining cases in the proof records. The selected Move starts a fresh linked chat because T3 Code imports schedule a turn before Ticketry can attach the verified checkout and tools.
- The person's T3 Code updates by itself. A T3 Code update can break the sync link or the chat page on one Mac. The readiness check and the version message are the only defences.
- The existing link is reported as access "auto"; a full-access link in each direction may be needed, which the person sets up in T3 Code.
- Twenty-one places in the code assume one writer (ticket numbers, revisions, ranks, hard deletes, local auto-increment keys, the status log's cursor, automatic launch from transition records and others). Step 1 is the largest part of this story, as the person was told.
- A Mac with a wrong clock can win clashes it should lose.
- Between colleagues, the full-access link that sync needs gives each person the other's whole T3 Code: projects, settings and further links. The person accepted this for now (H4). Whether a link can join two people's T3 Code at all is unproven until Proof 1.
- Several chats on one ticket can edit the same files at once, on one Mac in one worktree and on two Macs through one branch. The person expects agents to sort out what follows (H8, H10).
- A provider sign-in on a shared machine is used by everyone who launches there (H3).
- Sync travels through T3 Code, so it needs T3 Code's server running on both Macs, not only Ticketry. In the T3 Code source read here, the desktop app stops its server when the app quits, and T3 Code's own background service cannot share a home with the desktop app. A Mac where Ticketry runs in the background but T3 Code has been quit is unreachable. Ticketry never starts T3 Code; the footer notice is the only signal. Proof 1 should record this on the installed versions.
- Today, closing Ticketry's main window exits the app. Step 4's switch changes that for the first time, and nothing in the repository runs without a window yet.

**Corrections to existing documents, to make in the same change.**

- The context map says the status feed publishes only committed state moves. The code now publishes work-item, sprint, document and worktree facts.
- The Rust context file's process notes predate the in-process MCP listener, and its glossary still describes the sidecar arrangement that the no-sidecar cutover removed.
- No tracker or triage-label configuration exists under `docs/agents`; the `ready-for-agent` label was applied as a Ticketry tag. Running `/setup-matt-pocock-skills` would record the tracker and label vocabulary for later stages.

**The larger aim, beyond this Story.** A scheduler-free hive still leaves these for later Stories: tickets whose work is not code, a ticket's finished output, machines that are not Macs, and the parked Board server (CDN-3646).

**Related:** CDN-3613 and CDN-3615 to CDN-3620 (chat devices), CDN-3622 (closing a chat), and the plans dated 2026-12-07 and 2026-12-09 for the chat host, the attached server and the device choice.
