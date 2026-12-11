# Destination launch requests

A person chooses a Board Mac from the current-stage **Run item** menu
(**Add chat** when that is the button label). The current Mac remains the
default. The menu lists every other active Board Mac, so its
caret is present whenever this Mac shares a Board with another Mac. An
eligible peer is reachable, advertises launch consent, and has the ticket's
Module folder; it can be chosen. Any other Mac is listed disabled with one
reason that names the fix and the Mac where it is made. The menu can become
stale. The receiving Mac checks those facts it owns again before recording a
request.

Story 66 and H5 govern which Macs can be selected. An unavailable Mac stays
visible with its reason and cannot be selected. The receiver applies H5 to
starts, including stale requests. Run now performs the local Ideas-to-Implement
conversion. Run subtree and Serial schedule a local execution campaign. Run
item and Run now use the shared local [Module folder chooser](../../../studio/docs/design/required-module-folder-interaction.md)
by button and shortcut when a Board repository is available.

| State | Visible response | Next action |
| --- | --- | --- |
| Local device default | Existing Run item or Add chat | Press Run to start on this Mac |
| Verified and eligible peer | Named Mac in the existing device menu | Choose it to start there |
| Two active peers share a display name | Each row shows the name and last eight characters of its Board Mac ID, following the [chat-device chooser](../../../studio/src/features/agent-chat/server-mode/chatDevicePresentation.ts). Use full IDs for matching suffixes | Choose the row for the intended Mac |
| Peer cannot take the run (see the per-Mac table) | “Run on <Mac>” listed disabled, with one reason line | Make the named fix on the named Mac, or choose another device |
| Request pending | The main part reads “Starting on <Mac>…”, both parts are held and the menu closes; one request is in flight | Wait for the result |
| Answer lost | The origin can retry the same request identity | A previously accepted request returns the same run |
| Destination refuses | The response names the Mac and provides the reason | Change the setting or folder on that Mac, or choose another device |
| Accepted | The ticket can show the remote run’s Mac and Person | Open its chat when a verified view is available |

### Per-Mac row (2026-12-11)

Rows come from the Board roster (`LoadBoardSharingMacs`) minus this Mac and
departed Macs, plus any Mac the T3 link reports with a Board identity that the
roster has not returned yet. The first matching condition sets the reason
([boardRunAvailability](../../../studio/src/features/board-sharing/boardRunAvailability.ts)).
Example Mac “Mac mini”.

| # | Condition (first match) | Row | Reason line (tone) |
| --- | --- | --- | --- |
| 0 | No `launchOnMac` (browser development) or sharing off on this Mac | No Board rows; the caret appears only if a chat host is offered | — |
| 1 | No sync status read for the Mac yet | Disabled | “Checking Mac mini…” (muted) |
| 2 | Unreachable, this Mac’s Board link running | Disabled | “Mac mini is unreachable. Check that Ticketry is running there.” (attention) |
| 3 | Unreachable, this Mac’s Board link not running (its T3 link readiness is unavailable) | Disabled | “Can’t reach Mac mini. Check that Ticketry is running there and that this Mac’s default chat device is My T3 Code (Conversations → Chat devices).” (attention) |
| 4 | Version mismatch | Disabled | “Board sync is paused. Update Ticketry on <Mac>.” (attention) |
| 5 | Unqualified | Disabled | “Restore the full-access link to Mac mini in T3 Code.” (attention) |
| 6 | This Mac reports a T3 link fix for it | Disabled | The first fix, as in Settings, e.g. “Give this Mac a full-access link to Mac mini in T3 Code.” (attention) |
| 7 | In step, launches off | Disabled | “Mac mini doesn’t accept launches. Turn on Accept launches from other machines in Settings on Mac mini.” (attention) |
| 8 | In step, launch choice not yet reported | Disabled | “Waiting for Mac mini to report whether it accepts launches.” (muted) |
| 9 | Ticket has no Module | Disabled | “Put this ticket in a Module to run it on Mac mini.” (attention) |
| 10 | Folder query loading with no data | Disabled | “Checking Mac mini…” (muted) |
| 11 | Folder query failed with no data | Disabled | “Couldn’t check Mac mini’s Module folders. Open this menu again to retry.” (attention) |
| 12 | No available folder row for this Module and Mac | Disabled | “No folder for this Module on Mac mini. Choose one in Module Manager on Mac mini.” (attention) |
| 13 | All checks pass | Enabled “Run on Mac mini” | — |

Reachability comes first because consent is only last-known while a Mac is
away. Consent comes before the folder because it is off by default and is the
person’s explicit opt-in; fixing one may reveal the next. Opening the menu
reads the Module folders again, and earlier data stays shown while the read
runs, so a folder chosen on the other Mac after the ticket opened enables the
row in place without moving focus. Readiness kind and the link’s `board`
field no longer gate eligibility: a peer in step already proves the Board
link, and the destination checks again.

## Destination authority

The request names a WorkItem, Person, and request UUID. The receiving
adapter supplies its authenticated source Board Mac separately. The
destination verifies that association against its Board roster. Filesystem
paths, prompts, provider credentials and MCP state have no wire field.
The destination constructs the request through the normal launch policy,
using the requesting Person’s shared defaults and this Mac’s provider
sign-in and checkout. A new request is refused while the local launch
consent is off. The consent check is for starts only.

In Core, a remote start is refused before admission when launch policy
resolves a Stage Pipeline, including a pipeline generated for an owned run
worktree. A pipeline allocates run identities for its own steps. The remote
receipt reserves the identity of one ordinary launch. Use the destination
Mac's local Run action for the pipeline.

The [durable launch decision](../../../studio/src-tauri/crates/worktracking/ticketry-work-management/src/work_management/launch_policy/decisions.rs)
already persists the first resolved policy. The
[Launch Effect](../../../studio/src-tauri/crates/worktracking/ticketry-runs/src/persistence/launch_preparation.rs)
already guarantees one run and one executor for a stable request key.
The local destination receipt binds the peer and request to an immutable
launch intent and exact derived run identity. It supplies the initiating
Person to [board run capture](../../../studio/src-tauri/crates/worktracking/ticketry-board-sync/src/run_presence.rs)
when the run is first written. Identical retries reuse the launch; reusing
the key for different content is refused. Status carried back contains
only the destination name, code, and run identity as applicable.

The receipt is an internal immutable transaction record. Existing generated
WorkItem or AgentRun writes cannot authenticate a peer, reserve a request
identity and execute the destination's provider and workspace effects
together. The registry records the named link operation. Its two-board
case exercises the production policy and execution seam without adding public
CRUD for the receipt.

The process-owned Board transport sends the request over an authenticated
command connection. The two-board fixture uses the normal destination launch
with a scripted provider. The installed two-Mac launch and subsequent native
chat view still need live verification.

After a restart, generic reconciliation leaves an admitted Board decision
for authenticated retry. Terminal and T3 recovery check current consent and
the source Mac's membership and Person before starting a provider. Recovery
can still record a provider start that it has already observed.

## Review

Interaction-design review of the Board-Mac **Run on <Mac>** items in the Run
item menu, 2026-12-11, revised the same day after a person on a two-Mac Board
reported that there was no way to launch onto the Mac mini from the MacBook.
The menu is
[RunHostMenu](../../../studio/src/features/agents/run-host/RunHostMenu.tsx),
its button is
[RunItemAction](../../../studio/src/app/shell/ticket-workspace/selected-ticket/details/NormalRunAction.tsx),
rows are
[boardRunDestinations](../../../studio/src/features/board-sharing/boardRunDestinations.ts),
each row’s reason is
[boardRunAvailability](../../../studio/src/features/board-sharing/boardRunAvailability.ts)
and results are
[remoteRunLaunch](../../../studio/src/features/board-sharing/remoteRunLaunch.ts).

### Critique of the omitting menu

The first version left out every Mac that failed a check. When no Mac passed
and no chat host was offered, the caret went away too. The person had no
signifier, no state and no next step. That broke Visibility and
Discoverability (a feature that cannot be found does not exist for the
person) and Affordance (the caret was the only signal for “run elsewhere”).
It was the “disabled without explanation” anti-pattern in a worse form:
hidden, with no explanation. Send to in Chat Move already shows unavailable
targets with a reason, so omission was also inconsistent within the product.
The folder list was also read once per ticket, so a folder chosen on the
other Mac after the ticket opened stayed invisible until the ticket was
reopened.

### Changes

- Every other active Board Mac is listed. One that can take the run is
  enabled. Any other is `aria-disabled`, keeps its place in the arrow, Home
  and End rotation, and shows one reason line (per-Mac table above) tied to
  it by `aria-describedby`. A wait (“Checking…”, “Waiting for…”) reads
  muted; a fix reads in the attention colour; the text is always present, so
  colour is never the only signal.
- The caret is present whenever this Mac shares a Board with another Mac.
- A separator divides this Mac’s rows from the Board rows. Board rows carry
  `data-run-board-mac`. The menu is at most 320px wide and reasons wrap.
- Opening the menu reads the Module folders again. Earlier data stays shown
  while the read runs, and row keys do not change with reasons, so focus
  stays put as a row becomes enabled.
- A failed folder read is a reason, not an absence.

### Checklist

| Area | Result |
| --- | --- |
| Flows | Every Board Mac now has a path: choose it, or read the fix and where to make it. Happy path, refusal, lost answer and stale menu each end in a named result with a next step. Nothing is destructive. Pass. |
| States | Default, hover, focus, pressed, disabled-with-reason, checking (muted), pending and closed menu are defined. Loading: a Mac whose facts are not in reads “Checking <Mac>…”. Error: a failed folder read names the retry. Empty: with no other Board Mac the menu holds the local items and, without a chat host, there is no caret — there is nothing elsewhere to run on. Pass. |
| Feedback | The label changes within one render of the choice; a disabled row does nothing and the menu stays open; success and failure toasts differ in tone and words; the run tab opens when its chat is observed. Pass. |
| Affordances | Enabled Board rows look like local rows; disabled rows are muted with a not-allowed cursor and a reason, matching the unavailable chat row. Pass. |
| Motion | No animation is added. Pass. |
| Microcopy | “Run on <Mac>” is a verb phrase. Each reason says what is wrong and names the fix and the Mac where it is made, reusing the Board sync footer and Settings wording. Pass. |
| Accessibility | The caret opens with Alt+Down, Down or Up; arrows, Home, End, Enter, Space, Escape and Tab work across local, enabled and disabled rows; Enter or Space on a disabled row does nothing. Each row has an accessible name, and each disabled row an accessible description. Pass. |

### Same-name Macs

The original rows used a distinct Board Mac ID for dispatch but displayed
the same name, making the choices indistinguishable by sight and by screen
reader. The visible and accessible labels now share the same ID suffix.
Unique names display on their own. Checking and unavailable rows retain their
reason. Hover, focus and pressed feedback use the existing menu styles and
stable Board Mac keys. The selected identity appears in pending, confirmation,
refusal and Retry feedback. No other active Mac means the existing local-only
control applies. Skeletons and motion are unnecessary because the named row
can display its checking status immediately. Selection, cancellation and a
disabled row's recovery still use the existing keyboard and pointer paths.

Tests: `boardRunAvailability.test.ts` covers each reason and the roster
source, including duplicate-name suffix collisions. `RunHostMenu.test.tsx`
covers a disabled Board row's separator,
description, tone, keyboard reach and that it is never chosen.
`RunSplitButton.test.tsx` covers the caret with only blocked Board Macs.
`overhaulBoardRemoteLaunchAcceptance.test.tsx` covers keyboard choice,
identity reuse across a lost answer and Retry, refusals naming the Mac, a
Mac listed disabled for consent, folder or reachability, the folder read
again when the menu opens, and the pending label. The browser case
`@case-agent-launch-remote-mac` covers same-name choices, the local default,
disabled consent and unreachable rows, the exact request ID on retry and a
refusal naming the selected Mac.

### Open for a person

- Not built: a row that remembers the last refusal from a Mac until its
  status changes, and a timer that turns a long “Checking <Mac>…” into
  “Couldn’t check”.
- The installed-pair checks in the two-Mac checklist (lost answer, consent
  turned off, lost folder or sign-in) still need the real Macs.
