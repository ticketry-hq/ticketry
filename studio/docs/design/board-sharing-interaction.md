# Board sharing interaction

Settings already provides a narrow tab rail and a scrollable body. Board sharing uses a single tab with a Mac list and an inline confirmation. It keeps the selected Mac and its requirements in view while the person decides. Studio’s footer already holds terse commands and hints. Board notices use a separate live region so a peer’s status leaves local service health intact.

| State | Feedback and next action |
| --- | --- |
| Sharing off | Local copy stays here. A verified local connection enables the first-Mac name form. |
| Verification unavailable | Explain why linking is unavailable. Show no join or activation action. |
| Desktop checking local readiness | Show a status message until the local check finishes. |
| Desktop local check failed | Explain that local T3 Code links could not be verified and offer Retry. |
| Desktop local check complete | List reported local prerequisites and links. Empty state points to Linked environments. |
| Desktop activation available | Offer Turn sharing on after the local connection verifies Linked environments and both pairing permissions. The confirmation asks for the Person’s name. |
| Desktop activation unavailable | Explain which local prerequisite needs attention. Keep activation out of the keyboard order until Ticketry verifies it. |
| Desktop membership active | Show sharing on and offer Remove for each other active member. Offer Turn sharing off only when connected leave is available. |
| Desktop action pending or refused | Prevent duplicate submissions. Preserve the confirmation and entered Person on refusal, then show the reason and allow retry. |
| Local My T3 Code is not selected | "Set this Mac’s My T3 Code connection as the default under Conversations → Chat devices." No sharing switch and no Join. |
| Sharing off or on with no linked Mac | "Link another Mac through Linked environments in T3 Code." No Mac sections and no Join. Sharing can still be turned on, because the first Mac starts the board alone. |
| Mac requirements missing | List each missing prerequisite and its fix beside that Mac. |
| Mac ready | Offer Join board. Label Macs already on the board with their Person. |
| Join confirmation | Name the selected Mac, explain local replacement and backup, and require a Person choice. |
| Join refused | Preserve the form, the chosen Person and the remote-launch choice, re-enable Join board, and show the reason in an alert. A live run reads "End live runs on this Mac before joining a board."; pending run or workspace work reads "Wait for this Mac's pending run or workspace actions before joining a board." Neither carries a database-error prefix. Join board retries with the same choice. |
| Join complete | Show the backup path and ask the person to select Module folders. Desktop offers Reload Studio to open the joined board with its own workspace state. |
| Leave confirmation | Confirm that the local copy stays and sharing stops. Explain that returning unused ticket numbers needs a connected Mac. |
| Leave working | Keep the confirmation in place and prevent duplicate submissions. |
| Leave complete | Announce that the local copy remains. Distinguish confirmed return, absence of a connected Mac, and return without confirmation. |
| Remove confirmation | Name the Mac and say it will no longer sync. |
| Peer in step | No footer notice. |
| Desktop restarted before the first successful sync | Show each member as unreachable. The last launch choice is retained while disconnected. |
| Peer unreachable | Name the Mac and ask the person to check Ticketry there. |
| Peer version mismatch | Name the Mac that needs an update. |
| Peer link unqualified | Name the Mac and ask the person to restore the qualifying link in T3 Code. |
| Peer stopped to protect deleted work | Footer and that Mac's Settings entry: "Sync with <Mac> stopped to protect deleted work. Remove <Mac>, then join the board again from <Mac>." It stays until the Mac is removed; Remove stays beside it. |
| Join finishing (CDN-3890) | Footer and Settings: "Finish joining through <source>. Keep Ticketry open on <source> until this Mac catches up." The footer reports only the source Mac until the join completes, so the other Macs do not read as unreachable. |
| Join expired | Ticketry has already left the board. Settings says "This join expired. Join the board again." in place of "Check a linked Mac to join its board again."; Join board on each linked Mac stays offered. The footer is silent because sharing is off. |
| History kept for a Mac | Settings only, while sharing is on, one line per reason: "History kept for <Macs> until they catch up." (unnamed: "a Mac that has not synced yet"); "History kept for <Mac> until it finishes joining." (unnamed: "a Mac that is joining"); "History kept for <Mac> (removed) until the other Macs catch up." (unnamed: "a removed Mac"). This is healthy waiting, so the footer stays silent. |
| Remote chat opening | Keep the selected tab loading while the native view verifies and opens its linked T3 route. |
| Remote chat incompatible or unavailable | Keep the native view hidden. Explain protocol incompatibility separately from a failed connection. Offer an external link only when it can be verified. |
| Remote chat closed, evicted, or signed out | Close the native view and release its endpoint. A later selection checks the link again. |
| Peer reconnects or leaves the board | Clear its notice without moving focus. |

The runtime provides verified connection observations and domain operations. Generated Board Mac and Person relations provide membership and names. Existing Settings controls provide button hierarchy and status feedback. New behavior consists of the per-Mac diagnostics, consequential confirmations, and peer notices.

## Review

- The sharing switch keeps a stable accessible name and reports only the saved runtime state. Keyboard activation opens the confirmation without changing that state.
- Join and remove name the affected Mac. The confirmation receives focus, names the effect, and lets the person cancel. A failed join preserves the selected Person and explains the refusal.
- The backup path is selectable text. Open Module Manager leads to the existing Module folder controls.
- Footer updates announce peer failures without moving focus. Healthy peer status leaves the footer visually unchanged.
- Automated coverage drives Settings and footer through a disposable browser runtime. The two-Mac checklist covers qualifying links, transport recovery, and backing up a real board after the T3 Code runtime is verified.

### Review: refusals and empty states (CDN-3680, CDN-3681, 2026-12-11)

Critique of what was there:

- **Microcopy (error recovery).** A join held back by a live run or pending work reached Settings as "Custom Error: End live runs…". The database prefix was jargon and made a plain refusal look like a crash. The backend now carries a typed refusal, and the desktop command maps it to its sentence. The frontend does not strip text.
- **Visibility.** The My T3 Code and empty-list states already said where to make the fix, but no test held them. Browser cases now pin each sentence and the absence of the sharing switch and Join.

Checklist:

- Flows: a refused join leads back to the same form with the same Person, and Join board retries it. Cancel still closes the form. No dead end.
- States: the refusal is an error state in an alert with text, not colour alone. The empty state gives the next action. Join is never offered in the My T3 Code state.
- Feedback: Join board shows "Working…" and disables the fieldset until the answer arrives, so the person cannot submit twice. The refusal replaces it as soon as the command returns.
- Microcopy: each refusal says what holds the join back and what to do. Both are whole sentences without "Custom Error", "T3" internals or a listener name.
- Accessibility: the alert is announced without moving focus, and the form stays in place for a keyboard retry. Not checked: whether focus survives the submit button being disabled while the join runs.
- Open, for the person: the My T3 Code sentence names Conversations → Chat devices but has no button to go there. The pending-work sentence says "Wait" without saying when to retry, and the refusal does not name the running ticket.

## Per-Mac readiness list

Each linked Mac's section lists what is missing on either side of its T3 Code link. This Mac reads its own facts. The other Mac reports its side over the Board command link. Ticketry never claims a fact the other Mac did not report.

| State | Trigger | Shown in the Mac's section | Next action |
| --- | --- | --- | --- |
| Checking | Settings opens or Retry | The panel's "Checking T3 Code links on this Mac and linked Macs…" status; each Mac waits at most ten seconds | Wait |
| Link from this Mac lacks full access | This Mac's T3 Code reports a non-full-access link | "Give this Mac a full-access link to <Mac> in T3 Code." | Fix on this Mac |
| Link back lacks full access or is missing | The other Mac reports its link to this Mac | "On <Mac>, give T3 Code a full-access link back to this Mac." | Fix on that Mac |
| Other Mac's Preview tunnel off | The other Mac reports the switch off, or its T3 Code refuses the tunnel | "On <Mac>, enable the preview tunnel in T3 Code." | Fix on that Mac |
| Not checked | The Mac is not on this board yet, unreachable, on an older Ticketry, silent, or its T3 Code did not report the switch | "Not checked on <Mac>: its full-access link back to this Mac and its preview tunnel." After a refused tunnel only the link back is named; when the Mac reported a missing link back but not its tunnel switch, only the tunnel is named. Join stays available because the join check verifies the link itself | Join, or reopen Settings once the Mac is reachable |
| Ready | The other Mac reported both facts and nothing is missing | No list | Join or nothing |
| This Mac's Preview tunnel off | This Mac's T3 Code reports the switch off | Local list: "Enable the preview tunnel in T3 Code on this Mac." | Fix on this Mac |

The items are a plain list read in order, with no colour-only signal. They add no focus stops, and checking moves no focus.

Review (interaction checklist):

- Feedback: the panel status covers the whole wait, including the other Macs, and each Mac's wait is capped.
- Microcopy: each fix names the Mac where the person makes it. A Mac that could not be asked says so rather than looking ready. The "Not checked" item names only the facts the Mac did not report, so it never contradicts a fix listed above it.
- Constraints: "Not checked" never hides Join, because the join check verifies the link itself.
- Accessibility: the items are text in a list. They use no colour signal and add no focus stop.
- Open: the only way to re-check a reachable Mac that was not checked is to reopen Settings. A per-Mac "Check again" control would replace the panel with its loading state and lose focus, so it needs a focus-return design first.

## Connected Leave number return

| State | Settings feedback | Action |
| --- | --- | --- |
| No connected return was prepared | The initial Leave still reports that no connected Mac was available. | None |
| Receipt saved, acknowledgement missing | Sharing is off. The local copy remains available. The number return is unconfirmed, including after restart. | Retry number return |
| Retrying | The status announces the retry and prevents duplicate input. | Wait for a result |
| Original Mac unreachable or refusal | The result remains unconfirmed and the existing local board stays available. | Retry when the original Mac is reachable |
| Acknowledgement saved | The status says unused ticket numbers were returned. Focus stays in the status when the Retry button goes away. | None |


### Review: join and history notices (CDN-3890, 2026-12-11)

Critique of what was there: a joining Mac showed every Mac but its source as
unreachable, and told the person to check Ticketry on Macs that were simply
waiting. A lapsed join left the generic "Check a linked Mac" line, and a sync
stopped to protect deleted work would have read as an outage, which asks for
the wrong fix.

Checklist:

- Flows: each notice names its way out: keep the source open, join again, or remove the Mac and join again from it. None is a dead end.
- States: the table above covers the four new states. Each notice clears when the runtime reports the change, because the journal facts are part of the published peer snapshot.
- Feedback: the notices arrive through the existing `desktop-board-membership-changed` refresh. No polling was added in the page.
- Microcopy: whole sentences naming the Mac. No journal, tombstone or acknowledgement terms.
- Accessibility: the footer stays a polite `role="status"` region. Settings lines sit in their own "Board history" status region, so they are announced without moving focus. Text carries the meaning; no colour is used.
- Open: the protected state relies on the receiving Mac's refusal text beginning "Sync stopped to protect deleted work". The join refusals ("Finish joining through <name> first", "This join expired…", "This Mac joined through a removed Mac…") read as unreachable to the peer classifier; the page corrects the first two with the journal state. A join through a removed Mac has no notice of its own yet.
