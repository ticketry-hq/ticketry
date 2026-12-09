# CDN-3623 Make this multi-device ready: grill decisions

Interview with the person on 2026-12-09, in a chat with multiple-choice forms. Every row under "Decided" is the person's own answer. The interview is complete: the person confirmed the defaults and answered "Yes, move to Spec".

Supporting facts, read from T3 Code's source at `t3@0.1.14` (`d0773a65`):

- [`t3-multi-device-facts.md`](t3-multi-device-facts.md): how T3 Code works across machines.
- [`t3-carry-ticketry-traffic.md`](t3-carry-ticketry-traffic.md): how Ticketry's own traffic can travel through T3 Code's connections.

## The goal, in the person's words

> I wanna be machine agnostic. I should be working on my mac and then should be able to continue on my laoptop and not even notice that I switched the machine.

A "home machine" the person has to think about is against this goal. The person rejected a question about which Mac is always on for that reason.

## Decided

### Scope

| # | Decision | Answer |
| --- | --- | --- |
| 1 | Devices | Macs only. No Linux, cloud or Windows machine. Any number of Macs may share the board; it is tested with two. |
| 2 | Phone | Unchanged. It keeps chats through the T3 phone app and gets no board. |
| 3 | People | The person's own devices only. No teammates, accounts or per-person permissions. |
| 4 | Editions | Built in shared code for both editions with no edition gate. Checked on Pocock only. |
| 5 | Terminal runs | Nothing new. The person said: "The sync is for the chat only. The terminal path is scheduled for deprecation." A terminal run shows which Mac it is on and its status. No live window, no remote launch, no Move. |

### The board

| # | Decision | Answer |
| --- | --- | --- |
| 6 | Board data | **Full sync.** Every Mac holds a full copy of the board and can change it at any time, including while the other Mac is off. No Mac is special. The person was told this is the largest build. |
| 7 | What syncs | Tickets, states, order and descriptions. Workspace setup: projects, modules, workflows, issue types, labels, prompts and launch rules. Preferences: appearance, keyboard shortcuts, default host and similar Settings choices. "Where you were": the open project and open ticket tabs. |
| 8 | What stays per Mac | Folder locations, provider sign-ins and anything else that describes the machine. |
| 9 | Documents and attachments | **Sync with the board.** A ticket's design-directory files (under `spec/` in the module folder, ignored by git here) and its attachments are copied to every Mac that has the module's folder. |
| 10 | "Where you were" timing | Live, like other data. Whichever Mac was touched last sets the open project and tabs. |
| 11 | Clashes | Changes made apart merge silently by fixed rules, with no prompt. The later edit wins, per field. |
| 12 | Clash edge cases | A ticket deleted on one Mac and edited on the other is kept. A state move made apart is kept even if the other Mac's changes would have blocked it. Each silent settlement leaves a line in the ticket's history. |
| 13 | Ticket numbers | **Reserved per Mac.** While connected, each Mac sets aside a small batch of upcoming numbers. A number never changes once given. Gaps and out-of-order numbers are accepted. |
| 14 | First join | The joining Mac takes the board of the Mac it joins. Its old board is saved as a backup file and is not merged. |
| 15 | Joining is opt-in | Settings lists the Macs linked in T3 Code. The person switches one on once and confirms; that is the moment of decision 14. |
| 16 | Version mismatch | Sync pauses and a notice names the Mac that needs updating. Each Mac keeps working alone. Sync resumes by itself when versions match. |
| 17 | Connection status | Shown only when something is wrong: a footer notice while a Mac is unreachable. Nothing is shown while synced. Runs on an unreachable Mac show their last known state. |

### The connection

| # | Decision | Answer |
| --- | --- | --- |
| 18 | Transport | **T3 Code only.** Ticketry rides on T3 Code's link and opens no network listener and no pairing of its own. If the link is missing, each Mac works alone. The person's first words on this: "I wanna see if we can multiplex this over the t3 code, if not I wanna do this over Private network." So a private-network connection (same network, or Tailscale, which is installed on this Mac) is the person's stated alternative **if T3 Code turns out not to carry it**. Building both at once was rejected. Rows 18 to 20 rest on a path read in source and never run: see "Unproven" below. |
| 19 | Which T3 server | **My T3 Code only** (the person's own T3 Code, "attached" mode). The built-in chat host gets no multi-device. The interviewer recommended Ticketry's own server for predictability and testability; the person chose My T3 Code after reading the comparison. |
| 20 | Pairing | Reuse T3 Code's existing link between the Macs. Ticketry builds none. |
| 21 | Sync port | Ticketry's local sync port accepts only a Ticketry that proves it came through the person's T3 Code link. |
| 22 | Other Mac's app closed | **Background service.** Ticketry installs a background part that keeps syncing and accepting launches with the app window closed. It starts at login once a Mac shares the board. |

### Running work

| # | Decision | Answer |
| --- | --- | --- |
| 23 | Running work | Stays on the Mac it started on. The other Mac shows the chat live and takes typing. |
| 24 | Remote launch | From Ticketry on one Mac, the person can start a chat run that executes on another Mac. |
| 25 | Launch default | The Mac the person is on, unless they pick another in the launch menu. Another Mac is offered only while it is reachable and has the module's folder. This extends CDN-3619. |
| 26 | Agent's setup | An agent running on a Mac uses that Mac's Ticketry, provider sign-ins and folders. |
| 27 | Repository missing on a Mac | The board works anyway. The repository arrives when the person opts to clone. |
| 28 | Worktree tracking | The board tracks which worktrees exist on which Mac, at least those made by Ticketry or T3 Code. |
| 29 | Code travels through the git remote | When both Macs have the same worktree, code moves by commit, push, then pull on the other Mac. It never travels directly between Macs. |
| 30 | Uncommitted changes | Ticketry makes a checkpoint commit on the ticket's own branch with a clear "sync checkpoint" message, then pushes. Ignored files such as `.env` stay behind. |
| 31 | Both Macs changed the worktree | Stop, change nothing, say so, and offer to launch an agent to resolve the conflict. |
| 32 | One action: Move | A single "Move to this Mac" action syncs the code and moves the chat together. It is offered when the ticket's agent is not mid-turn, and works from either side ("Move here" or "Send to <Mac>"). There is no separate code-only sync action. |
| 33 | Move limits | Both Macs must be awake. The module needs a git remote and push rights; a module with no remote cannot be moved. |
| 34 | Move with no worktree on the destination | Move pushes the branch from the other Mac, creates the ticket's worktree on the destination from that branch, then moves the chat. If the destination lacks the module's folder too, it first asks the person to clone or choose a folder. |

### Delivery

| # | Decision | Answer |
| --- | --- | --- |
| 35 | Order | 1. Board sync. 2. Live chats from the other Mac. 3. Move (hand-off) between Macs. 4. Everything else: launch on the other Mac with clone, and the background service. Each step is usable by itself. The person: "From a product pov, that's what I would like." |

## Rejected

- One Mac as the holder of the board with the others as clients, with or without a local read copy.
- A separate board per Mac shown side by side (T3 Code's exact shape).
- Work that follows the person automatically when a ticket is opened on another Mac.
- A cloud relay built by Ticketry.
- Building Ticketry's own private-network connection alongside the T3 Code one as a standing fallback. (It remains the alternative if T3 Code cannot carry the traffic: decision 18.)
- Ticketry's own built-in chat server as the link between Macs.
- Merging two existing boards at first join.
- A hidden sync branch for uncommitted changes, and syncing committed work only.
- Live or view-only terminals from the other Mac.
- Renumbering tickets on a clash, and numbering on first sync.

## Unproven, and open checks

- **The T3 Code path was read in source and never run.** Redeeming a `peerLinks.pairClient` credential from a program that is not T3's own client is inferred. Whether that needs DPoP was not found. The first task of the build is a runtime proof on the T3 Code versions actually installed on both Macs, not only 0.1.14. If the proof fails, decision 18's alternative applies.
- **The existing link may not qualify.** `t3_environment_links` reported the Mac mini link with `"access":"auto"`. The source says `pairClient` needs a full-access link. Whether a link exists in the reverse direction is unknown.
- **The delivery order hides a dependency.** Clone sits in step 4, but document sync (decision 9, step 1) and Move (step 3) both need the module's folder on the other Mac. Step 1 needs at least a per-Mac folder choice for a module.
- **The chat view's connection catalog is empty today.** Answer 4 of `docs/plans/2026-12-09-chat-device-choice-decision.md` found it empty and said not to rely on it. A typeable live chat from the other Mac depends on the view holding a connection to that Mac.

## Consequences the Spec must work out

These follow from the answers and the facts. None was put to the person as a choice.

- **Requirements on each Mac** (from `t3-carry-ticketry-traffic.md`): Ticketry in My T3 Code mode; T3 Code's Labs setting "Linked environments" on; a full-access link in each direction, because links are one-way; the preview tunnel left on; Ticketry's session on its own T3 Code holding `access:write`. Ticketry can check these and say what is missing. It cannot change the person's T3 Code.
- **Sync channel:** `peerLinks.pairClient` on this Mac's T3 Code yields a one-time sign-in to the other Mac's T3 Code. With that session, `GET /api/preview/tunnel?port=N` opens a two-way connection to a loopback port on the other Mac. Ticketry therefore needs a loopback-only TCP listener with its own authentication (decision 21). Today its only listeners are the unix socket `mcp.sock` and the loopback planner.
- **Phase 6 rules that this story changes:** D10 (the attached server is reached only at `127.0.0.1`), the non-goal "an attached server on another machine", and the device-choice note's "linked environments on other machines are not offered". The safety rule about the person's own T3 Code (never start, stop or signal it; never touch `~/.t3` or ports 3773–3783 in tests) still holds, which makes the real path hard to test automatically.
- **T3 Code is not pinned in attached mode.** The person's T3 Code app updates by itself, and the two Macs can differ. The facts above were read at 0.1.14 only.
- **Remote launch needs no cross-machine MCP.** With a full board on every Mac, the launch can be performed by Ticketry on the Mac that runs the agent, so the run row, the per-run `ticketry-hook mcp` server and the watcher are all local to that Mac. The asking Mac only sends the request.
- **Live chat:** a chat view on this Mac must hold its own connection to the other Mac's T3 Code to be typeable. Through this Mac's server alone it is read-only.
- **Move and T3's thread hand-off:** T3's own move carries a git bundle into a new worktree. Decisions 29 to 32 say code travels through the git remote into the tracked worktree. The Spec must settle how the conversation moves without T3's bundle fighting that.
- **"Later edit wins" needs a clock rule** that does not depend on the two Macs' clocks agreeing.
- **Every write path assumes one writer today:** ticket numbers, ranks, revisions, workflow gates and the data-directory ownership lock.
- **Background service:** the desktop process owns the database today. A background part that syncs and launches with the window closed changes that ownership.
- **Related tickets:** CDN-3617 (several chat environments connected at once), CDN-3618 (chat devices in Settings), CDN-3619 (device choice at launch), CDN-3620 (show which device a chat runs on).
- **Not covered by the interview:** how a second Mac gets the Pocock build. Today it is a hand-repackaged app.