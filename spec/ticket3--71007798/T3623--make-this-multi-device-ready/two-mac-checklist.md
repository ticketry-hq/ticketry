# Two-Mac checklist

Run the live checks by hand on your two Macs. Keep the probe evidence for each direction and link type. The scripts never read T3 Code's data directory or manage its processes, links or settings.

For the final feature build, use the [repeatable acceptance runbook](../../../scripts/t3-multi-device-proof/README.md) to transfer one identified bundle, prepare disposable profiles on both Macs, and record the smoke results. Use the existing authorized T3 Code links. Keep board replacement, destructive recovery and signed login under the operators' control. Run reply-loss, clone continuation, remote Workflow, version recovery and signed login/update after the baseline smoke.

On December 11 the existing T3 Code link delivered and ran the read-only fixture preflight on the Mini. The script found macOS 27.0 on arm64, Bun 1.4.2 and the package inspection tools. This records script execution on the remote Mac. Product smoke results still need a prepared Ticketry bundle.

## Proof 1 · CDN-3666

The [probe](../../../scripts/t3-multi-device-proof/probe.mjs) follows the existing chat host's
[HTTP sign-in](../../../studio/src-tauri/crates/execution/ticketry-chat-host/src/attached_auth_http.rs),
[WebSocket tickets](../../../studio/src-tauri/crates/execution/ticketry-chat-host/src/ws_ticket.rs) and
[RPC framing](../../../studio/src-tauri/crates/execution/ticketry-chat-host/src/rpc_envelope.rs).
Its new pieces are peer pairing, a disposable binary listener, and remote embedded sign-in.
Run the isolated fixture with `bun test scripts/t3-multi-device-proof/probe.test.mjs`.
The fixture binds loopback on ephemeral ports and accepts no configured T3 endpoints.

### Prepare

1. Use the same Ticketry source checkout on both Macs. Record each T3 Code app version and note the link directions currently configured in T3 Code. Identify each Mac's own T3 Code HTTP origin and confirm its environment ID from `<origin>/.well-known/t3/environment`. The probe checks that ID before exchanging a local pairing code. Keep local and peer IDs distinct. For each direction, note the network path (Thunderbolt/LAN, Tailscale or T3 Connect).
2. Start with the existing links and settings. In particular, keep the existing `auto` access for the first attempt if present. On the Mac running the dial or chat command, open T3 Code's **Settings → Sharing & access → Authorized clients → Create link** for that Mac. Create a fresh client link for each attempt and use **Copy code only**. Paste the code into the command's hidden prompt without opening the pairing link.
3. Use disposable proof sessions and a disposable thread for these checks. Never paste tokens into the result or pass them as shell arguments. The snippets use silent zsh input followed by stdin. Keep only the probe's redacted output. A plain HTTP route sends credentials without TLS, so use it only on the trusted private connection agreed for the proof.

### Pair and exchange bytes

For a transport-only first pass, run `bun scripts/t3-multi-device-proof/probe.mjs --manual listen --echo-only` on the destination. Keep its Terminal window open, use its printed port and add `--echo-only` to the dial command below. The destination listener echoes bytes on loopback. If you use a standalone echo listener, verify that one local connection can echo again after at least 16 seconds of silence before the three-minute hold. The dialler reports `listenerVerification: "skipped"`. Record the byte result under transport and leave the listener-side origin row pending. If T3 returns HTTP 404 with `x-t3-tunnel-port-refused`, verify that the destination still has the listener on that port before using another pairing code.

On the **destination** Mac, from the repo root:

```zsh
bun scripts/t3-multi-device-proof/probe.mjs --manual listen \
  --local-origin "$destination_loopback_origin" --local-id "$destination_id"
```

The command validates the destination identity and prints `listeningOnLoopback`. Use the printed port as `listener_port` on the source Mac. It binds a disposable loopback TCP endpoint, with no Ticketry state behind it.

On the **source** Mac:

```zsh
read -rs 'pairing_code?Source T3 Code client pairing code: '
printf '\n'
printf '%s\n' "$pairing_code" | bun scripts/t3-multi-device-proof/probe.mjs --manual dial \
  --local-origin "$source_origin" --local-id "$source_id" \
  --peer-id "$destination_id" --port "$listener_port" --hold 180
unset pairing_code
```

1. Record the reported link access and status, both server versions, source and destination scopes, OAuth result, session check, initial binary round trip and repeated round trips on the same socket over three minutes. The destination emits a binary greeting before echoing the source's arbitrary binary data. HTTP and WebSocket errors are reported by step, without credential-bearing URLs, headers or response bodies. A successful exchange prints `redeemedWithoutDpop: true`. On a refusal, record the HTTP status and whether the server challenges for DPoP. A refusal without a DPoP challenge leaves the requirement unresolved. This probe exercises the no-DPoP exchange.
2. On the destination verify the log shows `validAccepted: true` before the first echo. The source presents a fresh RPC ticket over the stream, separate from its media tunnel ticket. The listener checks it once by opening `/ws` on its verified loopback T3 Code. Record this as a positive session check. The product still needs to bind subsequent connections to the pair key.
3. Swap source and destination and rerun. If an `auto` link is refused and you choose to create a full-access test link in T3 Code, repeat with that access and record the difference in each direction. Keep scope and preview settings comparable. If a direction has no eligible link, record why.
4. In both directions, repeat with a fresh source pairing code and add `--source-scope "access:read access:write orchestration:read orchestration:operate"`. The probe requests this restricted scope during the source OAuth exchange. Confirm the reported source scope includes `access:write` and excludes `terminal:operate`. Record whether the destination token received `terminal:operate` and whether the tunnel worked. An access failure before remote redemption gives no destination scope result.
5. Add `--idle 130` and remove `--hold 180`. The probe compares the selected origin with the tunnel hostname reported by the destination’s read-only T3 Connect status. Only `usesT3Connect: true` identifies a T3 Connect idle result. To select it explicitly, add `--route "$t3_connect_origin"`. The address must be among the origins returned by source T3 Code. Record the elapsed idle time and close code if disconnected, or the second round trip if still open. Run a separate three-minute hold on the same selected route to compare periodic traffic with silence. Mark T3 Connect as not run if neither link offers a verified route.
6. During a separate `--hold 180` run, quit destination T3 Code yourself after the first successful round trip while keeping Ticketry and the listener running. Record time to close or failed read, Ticketry's observed state, whether a new attempt connects while T3 Code is down, and recovery after you reopen it. Repeat with source T3 Code quit mid-session to distinguish a direct-to-destination tunnel from ability to create a new session.
7. Repeat the baseline with a consenting second person's T3 Code, recording account and routing setup and observations in both directions for distinct T3 Connect accounts and without Connect if available. Record **Not run** for any configuration you cannot arrange.

### Embedded chat sign-in

1. On the destination open a disposable thread and copy its thread ID from its route. Use a linked route with a non-loopback origin. On the source compile the WebKit wrapper, which opens with an empty nonpersistent data store:

   ```zsh
   export proof_webview_dir="$(mktemp -d)"
   swiftc -module-cache-path "$proof_webview_dir/cache" \
     scripts/t3-multi-device-proof/ChatView.swift -o "$proof_webview_dir/ChatView"
   ```

2. Create another fresh source pairing code. A separate peer credential is required because the previous dial already spent its credential.

   ```zsh
   read -rs 'pairing_code?Source T3 Code client pairing code: '
   printf '\n'
   printf '%s\n' "$pairing_code" | bun scripts/t3-multi-device-proof/probe.mjs --manual chat \
     --local-origin "$source_origin" --local-id "$source_id" \
     --peer-id "$destination_id" --thread "$destination_thread_id" \
     --webview "$proof_webview_dir/ChatView"
   unset pairing_code
   ```

3. Record whether the visible conversation is the intended destination thread, whether sign-in completes and whether it shows a composer or a refusal. A route-load event alone cannot establish sign-in. If you test writing, use the disposable thread. Close the window, then repeat in the other direction.
4. Press Ctrl-C to stop the proof listener. Use T3 Code's Authorized clients, if available, to remove the disposable proof sessions you created. Save the [Proof 1 result](proof-1-results.md).

The previous local embedded-chat spike demonstrated using `#token=` on a thread URL but did not test a linked remote origin. This wrapper exposes only a standard closeable macOS window with WebKit's own page. Navigation stays at the selected origin and there is no Ticketry bridge.

| State | Visible feedback | Next action |
| --- | --- | --- |
| Starting | Window title says Loading | Wait for the destination page, or close the window |
| Expected route loaded | Window title says Thread route loaded | Confirm that the actual conversation appears |
| Other route loaded | Window title says Check sign-in | Read any refusal and retry with a fresh credential |
| Navigation failed | Window title says Load failed | Close and confirm the address and sign-in |
| Closed | The probe returns to the terminal | Re-run with a fresh credential if needed |

## Board link through T3 Code · CDN-3679

Use two disposable Ticketry boards and the qualifying My T3 Code links from Proof 1. Run this after the desktop transport is available.

1. Confirm both boards start with sharing off and no Board listener. Enable sharing on the first Mac and confirm one Ticketry Board listener binds only to loopback. Confirm the same on the other Mac after joining.
2. Join the second board from Settings. Record the existing link's route and whether the join and first sync pass without entering a second address or pairing code in Ticketry. Reopen both apps and verify the same pair resumes from its prior cursor.
3. Leave the connection quiet for three minutes. Change a disposable ticket from each Mac and check the other Mac receives both changes. Record the route and timestamps, including any reconnect. Use a second run with the opposite Mac starting first.
4. Turn off sharing on one Mac. Confirm that its listener stops, the peer notice names the affected Mac, and the local board remains usable. Rejoin a disposable board and verify it can replicate again.

## Proof 2 · CDN-3692

The procedure below is retained for optional T3 Code research. For this Story, the [Proof 2 decision](proof-2-results.md) selects the linked fresh-chat fallback and the Ticketry Move cases cover that path.

Use the installed T3 Code apps and an existing link between the two Macs. Record both app versions and the link's access level. Use disposable threads and a private scratch repository.

1. Put a small repository on a private remote accessible to both Macs. Push a disposable branch and fetch that exact branch on both. Set up T3 Code projects on both Macs for this repo. In a worktree on the source, open a fresh T3 Code conversation and add a unique harmless marker. Record the source conversation and the branch, HEAD and clean status. Before the first move, create the worktree for that same branch and HEAD on the destination.
2. Confirm both trees are clean and all source commits are on the remote. Run these commands inside the source worktree, using its current upstream. Use `git rev-parse HEAD`, `git branch --show-current` and `git status --porcelain=v1` in both worktrees to record the comparison.

   ```zsh
   git fetch origin
   git rev-list --count '@{upstream}..HEAD'
   git diff --stat '@{upstream}' HEAD
   git status --porcelain=v1
   ```

   Expect zero commits and empty diff and status output. This establishes that there is no user code delta to bundle. In the inspected T3 Code source the handoff creates a technical snapshot commit even for a clean worktree. Record any observed actual bundle or T3 Code message separately from the user-code comparison.
3. With the source thread idle, open its sidebar menu and choose **Continue on another machine…**, pick the destination Mac and matching scratch project, then choose **Move to [Mac]**. These labels come from the inspected 0.1.14 source. Record the labels and choices in the installed version, including whether it offers the existing worktree.
4. Before accepting anything on the destination, check whether the thread already exists there and whether the source is now read-only or points to the destination. Record any prompt that blocks transfer, then accept it by hand if offered. A limited-link **Make it a normal thread** action in the inspected source appears after transfer. Record it separately. Open the destination thread, find the marker, and record its actual workspace path, Git branch (or detached HEAD), commit and clean status. Compare `git -C "$destination_repo" worktree list --porcelain` before and after, including after a refusal. Use only bundle details the installed UI exposes.
5. If the first attempt refused the existing worktree or created a distinct one, repeat on a new clean pushed branch with no worktree checked out at the destination. Record whether T3 Code can create a usable worktree and keep the history there. Do not disturb the already existing worktree to make the first case pass.
6. Save the [Proof 2 result](proof-2-results.md). Choose the tracked worktree path if it worked, or adoption if T3 Code reliably makes a usable destination worktree. If neither works, leave the conversation-move ticket stopped and put the proposed fallback to the person. That fallback starts a new destination chat linked to the earlier readable one.

## Background operation and hidden login · CDN-3701 and CDN-3702

Use a packaged installation and a disposable shared board on both Macs. Record the edition and app version. The same Ticketry process owns the database throughout a window close and a Dock reopen.

1. With **Keep Ticketry running in the background** off, close the main window. Verify the app quits as before. Open it again and turn the switch on in **Settings → Startup**.
2. Close the main window. Confirm no window remains, the Dock icon remains, and the process continues without a second app or menu-bar item. Use the Dock icon to open the same window and verify the current ticket remains selected.
3. While the window is closed, use disposable runs to confirm MCP ticket moves, workflow auto-start, chat watching and hook ingestion. Change a board record on the second Mac and observe it sync both ways. With remote launches allowed, send a launch from the second Mac and confirm it starts exactly once.
4. Use Quit while the window is hidden. Check that the process exits, the board closes cleanly, and the second Mac reports it unreachable.
5. With the switch on, log out and in again. Check that the packaged app starts without a window, is reachable from the peer, and opens from the Dock. Switch off, repeat the login, and check that no app starts. Check that development and data-directory override launches never install or remove login registration.
6. With Ticketry running and its window hidden, install a signed test update. Check that the replacement process owns the same data directory, stays hidden, and resumes board and workflow activity. Use the Dock to open it. Repeat a visible restart and confirm that the new window opens normally.

On December 10, the joined Mini test app showed **Keep Ticketry running in the
background** on. Native Close Window attempts left its window visible and its
process and Board listener running. The Dock was inaccessible to automation.
Windowless sync, Dock reopen, Quit, login and update handback remain open.

Cause, found in the code on December 11: once a chat view is attached, the
main window holds two webviews, and Tauri's `get_webview_window("main")`
then finds nothing. Hiding on close, the Dock reopen and the remembered
visibility for updates all looked the window up that way, so they silently did
nothing while a chat was open. They now find it with `get_window`
(`main_window.rs`). Ticketry also had no menu-driven close: stock **Close
Window** is removed so `Cmd+W` closes the active tab (CODING-1547). **Window →
Close Window** (Shift+Cmd+W) now sends the same close request as the red close
button. For step 2, close once with the red button and once with Shift+Cmd+W,
each with a chat tab open, and record both.

## Join and history notices · CDN-3890

Use two packaged Ticketry apps (Mac A sharing, Mac B joining) and a disposable
board. Record both versions. Photograph Settings → Board sharing and the
footer at each step.

1. **Finishing a join.** Join Mac B through Mac A. Before the first sync
   finishes, Mac B's footer and Settings read **Finish joining through Mac A.
   Keep Ticketry open on Mac A until this Mac catches up.** No other Mac is
   reported as unreachable. Mac A's Settings reads **History kept for Mac B
   until it finishes joining.** Both lines clear by themselves once the join
   completes.
2. **Expired join.** Start a join on Mac B, then keep Mac A unreachable until
   the join offer lapses. Bring Mac A back. Mac B leaves the board by itself,
   its Settings reads **This join expired. Join the board again.**, and Join
   board is offered again. Its footer is silent.
3. **History kept.** Quit Ticketry on Mac B and change a ticket on Mac A. Mac
   A's Settings reads **History kept for Mac B until it catches up.** The
   footer shows only that Mac B is unreachable. Start Mac B, and the history
   line clears after it syncs. Remove Mac B while it is quit: Mac A's Settings
   reads **History kept for Mac B (removed) until the other Macs catch up.**
   (or **a removed Mac** once its name is gone) while another Board Mac still
   lacks its changes. Record which form appeared.
4. **Sync stopped to protect deleted work.** This needs a test build or a
   restored backup that replays a change Mac A already released. Mac A's
   footer and Mac B's Settings entry read **Sync with Mac B stopped to protect
   deleted work. Remove Mac B, then join the board again from Mac B.** It does
   not flicker off while Ticketry retries. Remove Mac B and confirm it clears.
   Record if no safe way to provoke it was available.

## Incompatible remote T3 Code

With one disposable chat selected in Ticketry on Mac A, use a test setup in
which Mac B advertises a T3 Code version incompatible with this Ticketry.
Confirm the tab names Mac B and shows **Open in T3 Code**, with no chat page
visible. Open the same thread in T3 Code and confirm the expected Mac and
thread. When Mac B reports a compatible version again, confirm the same
selected tab recovers without a Ticketry restart. Record both version pairs.
Leave the tab selected and do not press anything. Ticketry re-checks Mac B
about every 5 seconds, so the chat should appear within about 10 seconds of
the version matching. Record the delay. Then repeat with the tab left
unselected while the version changes, and confirm it shows the chat when you
select it again.

## Remote Board chat · CDN-3689

Use two packaged Ticketry apps on one disposable shared board, with the T3 Code
link from Proof 1 between the Macs. Start one disposable chat on Mac B from a
ticket in that board. Record both app versions, both T3 Code versions and the
link's route.

1. **Open and type.** On Mac A, open the ticket and select Mac B's chat tab. The
   tab label names the person and Mac B. Confirm Mac B's conversation appears
   inside Ticketry with a composer and no sign-in prompt. Type a short harmless
   message and send it. Confirm it appears in the same thread on Mac B, in
   Ticketry and in T3 Code. Record how long the first load took.
2. **Owning Mac unreachable.** With the tab still selected on Mac A, quit T3
   Code on Mac B, or take Mac B off the network. Select another tab, then
   select the chat again. Confirm the tab reads **Ticketry can’t reach Mac B.
   The chat may still be running there.**, names the Mac, keeps the person and
   Mac in its label, and offers **Retry** but no End or Close. **Last known**
   follows the Board link to Mac B's Ticketry. Expect it when Mac B is off the
   network. When only T3 Code is quit, record whether it shows. Press **Retry** while Mac B is still away and confirm the message
   stays. Bring Mac B back, press **Retry** once, and confirm the same
   conversation loads with no restart. Record which way you made Mac B
   unreachable, and repeat with the other way if you can.
3. **One web store per environment.** On Mac A, open a local chat (this Mac's
   T3 Code) and Mac B's chat in turn. Confirm each shows its own conversation
   and sign-in, and that switching between them never signs one out or shows
   the other's threads. Quit and reopen Ticketry on Mac A, then confirm both
   load again. Repeat from Mac B with a chat started on Mac A.
4. Remove the disposable chats and any authorized clients the run created from
   T3 Code's **Authorized clients**. Record each step as passed, failed (with
   what you saw) or **Not run**.

## Remote launch consent

Check that both Macs start with **Accept launches from other machines** off.
Confirm the same optional choice appears when enabling sharing or joining a
disposable board. Enable it on Mac B and check that Mac A can offer Mac B as
a connected launch destination within a few seconds. Disable it on Mac B and
confirm Mac A removes it. A stale launch request must be refused by Mac B.
An already open chat on Mac B can still be continued and ended. Remove and
rejoin a disposable peer if needed to check that board data does not carry
either Mac’s local setting.

### Board sharing Settings and footer

- [ ] In each edition, start with sharing off. Use My T3 Code and compare the linked Mac names and Person labels in Settings.
- [ ] Turn off each T3 Code requirement independently and check its named recovery action. Reconnect with a new pairing link to restore missing permissions.
- [ ] With both Macs sharing, on Mac B lower its link to Mac A below full access, then turn off Mac B's Preview tunnel. Reopen Settings on Mac A after each change and check that Mac B's section names each fix "On Mac B". Quit Ticketry on Mac B and check that Mac B shows "Not checked on Mac B" and no longer looks ready.
- [ ] Join a second and third Mac. Confirm the replacement before entering a Person, verify the backup path exists, and choose Module folders. Attempt joining while an agent runs and check that Settings reads "End live runs on this Mac before joining a board." with no "Custom Error:" prefix, and that the Join form keeps its Person. Attempt joining with an unreachable or nonsharing peer.
- [ ] Leave from one Mac and reopen its local board. Remove a different Mac and confirm it stops syncing.
- [ ] Disconnect a peer, run with mismatched Ticketry versions, then remove a qualifying T3 Code link. Check each footer notice names the right Mac and clears on recovery. Confirm local Studio service health and ticket edits remain available.

### Adopt a T3 Code worktree · CDN-3693

Use a disposable ticket with a linked Git Module folder and no Ticketry worktree.

- [ ] On Mac A, open a My T3 Code chat using a registered secondary worktree of that Module repository. Copy its thread link. In the ticket’s **Details**, choose **Adopt from T3 Code…**, paste the link, and select **Check chat**. Verify the chat title, checkout path and branch. Cancel once and confirm the ticket still offers **+ Worktree**.
- [ ] Check the chat again and select **Adopt**. Confirm **Linked from T3 Code** and open **View changes on** to see that checkout. On Mac B, verify `boardWorktreePresence` records Mac A, the ticket, branch, exact HEAD and `t3` origin. The worktree path stays on Mac A.
- [ ] From Mac A’s worktree details, confirm **Unlink worktree**. Verify the registration clears on Mac B, and the checkout, branch and untracked files remain on Mac A.

### Move and Launch folder setup

- [ ] Select each live chat on the ticket. Verify Move here appears for a remote chat and Send to names eligible Macs for a local chat.
- [ ] Make a source run mid-turn, turn off a destination’s launch consent, and disconnect a Mac. Check Move reports the appropriate unavailability and never offers to choose a folder on another Mac.
- [ ] On a Mac without a Module folder, Move here opens folder setup. Use the wrong checkout and recover by cloning the board repository into a chosen empty local folder. Confirm Move completes without a second click.
- [ ] Confirm the first message in the fresh destination chat names the ticket and links to the readable original. Confirm it can use its own ticket tools and sees the exact pushed Git commit on the named branch. Check the source run ends as moved and both tabs remain available.
- [ ] Lose the reply after the destination starts, then retry the same Move. Confirm the destination reports the same fresh run and thread, and the source settles once. Run in both directions.
- [ ] Change both worktrees and verify Move retains the original chat and both worktrees. Start the offered local resolution chat and check its prompt names both Macs.
- [ ] With a Module folder absent, Run item and Run now (button and keyboard) offer the same local clone or choose step. Check the dialog names the repository and the Mac that uses it. Confirm it launches once after the folder is linked.

#### Installed walkthrough, 2026-12-10

The first pass used identical ad-hoc debug bundles from the Story worktree,
disposable Pocock profiles, and installed My T3 Code 0.1.15 on Karthik’s MacBook
Pro and Chandy’s Mac mini. The Mini joined through the existing T3 link,
saved a replacement SQLite backup, and received the test ticket. Ticketry’s
Board listener on the MacBook was bound to `127.0.0.1`.

- **MacBook → Mini, Send to.** The source made and pushed `7c65906202bfd6190a87ac2f850052cdc0f53a59`
  (`sync checkpoint`) on the ticket branch. The Mini created its worktree at that
  commit and the fresh Sol chat’s first turn read the disposable ticket through
  its own scoped Ticketry tools. The first message linked to the original T3
  thread without credentials. The source recorded `moved` and its tab remained.
  The fresh run held the source’s Workflow mark, but the Board projection lost
  it and the remote tab displayed the chat without the mark.
- **Mini → MacBook, Move here.** The Mini pushed `1ef8750535c8ec2b587f1560d18450501beee07d`
  and Ticketry fast-forwarded the existing MacBook checkout. The destination
  refused before reserving a chat, and the old Mini chat stayed active. The
  source’s published Workflow mark disagreed with the Move receipt.
- **Other issues observed.** First pairing displayed My T3 Code as the default
  while Board sharing required an explicit choice. Cycling the default on the
  test profile let the Macs enroll. The MacBook chat view spent several minutes
  in its loading state. It later rendered the Mini chat during the reverse Move.

The return passed after the Workflow publication repair. The Mini reopened its
existing Board with the earlier admitted test bundle after a backup and a repair
of its disposable project counter from `0` to `2`. Gatekeeper blocked the later
bundle on the Mini, so the automatic startup repair was verified separately in
the Rust startup regression. The Mini republished the live chat’s Workflow mark
at sequence `46` and the MacBook acknowledged it.

The MacBook ran the full repaired build on its disposable Board. Its test launch
preference was set while that profile was stopped because Computer Use lost
access to the MacBook window. **Send to Karthik’s MacBook Pro** from the Mini then
settled once. It reused the existing checkout at
`1ef8750535c8ec2b587f1560d18450501beee07d` and preserved `RETURN-CHECK.txt`.
The new MacBook chat kept the Workflow mark, linked to the Mini conversation
without credentials, and completed its first turn using its own scoped Ticketry
tools. The Mini source retired and both Workflow tabs stayed readable on the
Mini. The failed earlier operation retained its
refusal receipt.

**Move here on the Mini** initially went pending while the MacBook was
unreachable. The source remained live. When the MacBook reappeared on the
Board, one Retry of the existing operation settled it. The MacBook recorded
source run `30a3d008` as moved and received one Mini destination run `bf374f4f`
with the Workflow mark. The new chat linked to the MacBook conversation and
completed one turn at `1ef8750535c8ec2b587f1560d18450501beee07d` after reading the
ticket through its scoped Ticketry tools.

The physical retry covered a peer that was temporarily unreachable.

**Conflict with edits on both Macs.** Each checkout held one different untracked
marker. Send to refused and showed **Start a local chat to resolve**. Both exact
marker hashes, both checkout heads, and the Git remote branch stayed unchanged.
The Mini Workflow chat stayed live and the MacBook had no new Move receipt. The
browser case verifies that the resolution prompt names both Macs. The installed
check stopped at the offered action.

Lost-reply recovery after destination start and automatic continuation from the
missing-folder clone path remain open on these Macs. The temporary Git test also
covers a divergent destination commit.

## Starting a new run on the other Mac

Use a disposable ticket with a Module folder on both Macs. In the launch menu
on Mac A, verify its own device is still the default. With Mac B connected,
consenting and ready, choose Mac B. Confirm one run is started there, shows
the initiating Person from Mac A, and can be opened from Mac A. Repeat the
same request after interrupting the answer and confirm the run ID is the
same. Turn off consent on Mac B and confirm Mac A can no longer offer it.
Check also that a destination that loses its Module folder or provider
sign-in gives a refusal that names the destination.

**Installed check, December 10.** On the Mini, the Run item chooser kept its
local default. One selection of **Run on Karthik’s MacBook Pro** started one
MacBook-owned Added chat under the shared test Person. It completed one turn on
the expected checkout, used its scoped ticket tools, and the result was readable
on the Mini. The Mini’s existing Workflow chat stayed live. The MacBook option
briefly disappeared while the peer reported unreachable and returned before the
selection. Lost-response replay and consent withdrawal remain open on the
physical pair.

The Mini then submitted one message from that exact MacBook-owned chat tab. The
same tab displayed the message and its `CDN3623-REMOTE-TYPE` reply. The MacBook
thread independently recorded the matching completed turn at 13:47:30 UTC.

## Physical recovery with disposable profiles, December 11

Both Macs ran the native Pocock development build from `8c18832f`, with stock scratch T3 Code 0.1.15, the same previously enrolled Board, and a synthetic provider. The native MacBook binary was rebuilt from that exact clean source before recovery. The Mini reused its verified native binary.

| Case | Observed result |
| --- | --- |
| Restart and catch up | Both apps restored the existing Board. The Mini's T3 Code was stopped for 81 seconds while Ticketry stayed running. Each Mac edited a different existing ticket. Both edits arrived after the same T3 identity returned. The MacBook's footer and run badge showed the Mini unreachable and Last known during the outage, then cleared. |
| Close with the chat owner away | While the Mini's T3 Code was stopped again, the MacBook moved the disposable Story to Cancelled. The Mini applied the move on reconnect and ended the exact existing local chat. The deterministic replay tests cover close followed by reopen and reclassification before the owner catches up. |
| Remote launch with no receiving window | The Mini used Run item to start one Added chat on the hidden MacBook. The incumbent Workflow chat stayed live. The Mini showed both exact tabs and the initiating Person. The MacBook's process and empty window inventory matched before and after the launch. |
| Consent change | The Mini turned launch consent off in native Settings. The reachable MacBook read the change in 3.99 seconds and disabled the Mini in Run item. The Mini received no launch. The previous consent value was restored after the check. The native command tests inject a stale request after withdrawal and verify the named refusal. |
| Clone and continue a launch | The MacBook published a separate Module and its private Git origin. The Mini chose Run in chat for its new ticket, cloned into an empty local folder, and approved trust for that synthetic checkout. The original action continued once, producing one Workflow run and one completed synthetic turn. Its working directory matched the new Module clone at the exact published Git tip. Both existing Smoke Module links stayed in place. |
| Quit while hidden | After the source T3 restart, the Mini read the MacBook as reachable and in step. The MacBook hid its window and quit at 17:26:50 UTC. Its Board listener and database owner exited while its T3 Code stayed up. At 17:26:54 UTC the Mini showed the named MacBook unreachable notice. |

## Core pipeline and run acceptance for CDN-3703 and CDN-3699

The Core browser case `pipeline-held-run-item` covers the independent
start. Core runtime tests cover the held pipeline, task-shell preservation,
remote replacement and handoff, and explicit retry on the original pipeline
run. The two-Mac recovery above covers an actual disconnected owner's close
and an Added launch alongside a live Workflow chat. The following installed
variants remain available for a later walkthrough.

- While a Core pipeline is held between steps, start an independent agent on the
  ticket and confirm that it is Added and the same pipeline owns future Workflow
  work.
- Close a ticket with Workflow and Added runs and an open task shell. Confirm
  each Mac ends its task runs, including on catch-up, and the shell stays live.
  Attempt a new agent start and check that its refusal explains how to reopen.
- In Core, exercise the pipeline's final state move with a remote Workflow chat
  on both a replacement and a handoff edge. Cut the owning Mac's link and
  confirm the final move stays held and names the Mac. After restoring the
  link, explicitly retry the held pipeline and confirm one exact End or handoff
  and a successful move without replaying the passed steps.
