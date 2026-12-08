# S3 interaction review: Settings > Phone

Phase 4 S3 and S4, built against `.scratch/t3-chat-host/phase-4/LLD.html`, revision 2.
This file follows the interaction-design skill: critique, state table, build, then
review checklist. It is based on the source and the component tests. The walk of the
checklist on the desktop build is S5's job, and this file does not claim it.

## 1. Critique (step 1)

The LLD's critique (six rows) still holds; it is not repeated here. The staged S2 code
raised four more points. Each names the principle, why it matters and the fix.

| What | Principle | Why it matters | Fix in S3 |
| --- | --- | --- | --- |
| `t3 connect status` can take 30 s, so the desktop answers from a cache with `connectChecking` and later sends `phone-connect-status` | Visibility of system status; latency | A panel that shows "not linked" while a fresh check is still running says something false. A panel that waits 30 s looks broken. | The T3 Connect line reads "Checking T3 Connect…" while a check runs, and the event updates it in place. The page subscribes to the event before it reads, so an early event is never lost. |
| Saving the route on the desktop withdraws any code on screen | Consistency between what the system did and what the page shows | A QR left on screen after the desktop has withdrawn it is a dead code that still looks usable. | The hook watches the route revision and clears the QR on every save or mode switch, withdrawing it too. A withdraw of an id that is already gone does nothing. |
| A revoke reply's `devices` can be `null` when the list cannot be read again | Error prevention; protect what is shown | Replacing the list with nothing would make every other phone look unpaired. | The revoked row is removed on its own. The rest of the list stays as it was. |
| The overview's address check is `null` when the check itself failed (`.ok()` on the desktop) | Visibility; recovery | There would be no verdict and no next step, while Pair still looked usable. | A new route row, "could not check", says the address could not be checked and offers Check again. Pair stays enabled, the same as Unreachable, because the desktop checks again before it makes a code. |

## 2. State table (step 2), reconciled with the staged S2 code

Every row of the LLD's table (D-54 to D-74) is kept. This section lists only what
changed, and why.

| Surface | State | Change | What the user sees | Reason |
| --- | --- | --- | --- | --- |
| Route | T3 Connect: checking (new) | Added | Spinner after 300 ms, then "Checking T3 Connect…". A result already on screen stays, marked as being checked again. The `phone-connect-status` event replaces the line. | `connectChecking` (staged `PhoneConnectCache`) |
| Route | T3 Connect: linked / not linked / unreadable | Trigger widened | Can now be set by the `phone-connect-status` event as well as by the read | as above |
| Route | Address: could not check (new) | Added | Attention icon, "This Mac could not check this address. Check again." Pair stays enabled. | `addressCheck: null` while the host is Ready |
| Route | Restart: done / no effect | Trigger narrowed | "No effect" is decided only from a T3 Connect status the desktop read after the restart: a `checking` read followed by its event. A cached read cannot decide it. | The connect cache stays fresh for 60 s; Restart invalidates it (`PhoneConnectCache::invalidate`), so the read on Ready refreshes |
| Route | Saving / mode switching | Clarified | A shown code is cleared at once and withdrawn. The desktop also withdraws it. | The staged save withdraws the code |
| Pair | Withdrawn: route changed | Trigger widened | Also fires when the route revision changes after any save | as above |
| Paired phones | Revoked / already removed with `devices: null` | Added | The row is removed and the status line is the same. The other rows stay. | `devices` is nullable in the staged reply |
| Panel | Not started yet | Clarified | Checking. After 5 s the panel reads once more. A second `notStarted` shows the chat tab's host-off view. | D-73 |

The final count is the LLD's 67 rows plus 2 new ones (T3 Connect checking, and
address could not check). Hover, focus and active are grouped per surface, as the
LLD groups them.

## 3. Build (step 3)

Code is in `studio/src/features/phone-pairing/` (no file is over 232 lines). The
runtime seam is `studio/src/runtime/phoneAccess.ts` and `desktopPhoneAccess.ts`.
Settings gains a **Phone** rail item in builds that offer chat, and an Escape
exemption (`data-escape-local`) so Escape in a confirm strip keeps it instead of
closing Settings. The rail items moved to `SettingsRail.tsx` to keep
`SettingsModal.tsx` from growing.

Departures from the LLD's file list. The route section is split into
`PhoneAddressRoute`, `T3ConnectRoute`, `CopyCommand` and `ConfirmStrip`. Small helpers
were added: `useAfterDelay`, `PhoneStatusMarks`, `PhoneHostBlock`,
`PhoneUnavailable`, `pairAvailability` and `pairedPhoneText`. The fake desktop
runtime lives in `src/test/phoneAccessFixture.ts`. `PhonePairingPanel.tsx` is 173
lines, against the LLD's target of under 160.

Every row of the Route, Pair and Paired phones tables, and of the panel table, is
covered by these component tests:

- `PhoneRouteSection.test.tsx`
- `PhonePairingCode.test.tsx`
- `PairedPhoneList.test.tsx`
- `PhonePairingPanel.test.tsx`
- `usePhonePairingCode.test.ts`

Overhaul cases 936 to 938 cover the three journeys end to end through the footer
and Settings.

## 4. Review checklist (step 4)

These results come from the source and the component tests (jsdom). They are not
from a run of the desktop build. The desktop walk (contrast, focus ring rendering,
VoiceOver, a real QR scan) is S5.

### Flows

- [x] **Happy path.** Choose a route, save the address, see the verdict, Show pairing
  code, then Phone paired and a highlighted row (overhaul-936).
- [x] **Every branch has a designed state.** Route mode, each verdict, could not
  check, T3 Connect linked / not linked / unreadable / checking, host off /
  starting / failed / notStarted.
- [x] **Every error leads to recovery.** Save failed → Retry. Read failed → Retry.
  Revoke failed → Retry or Keep. List failed → Retry. Code failed → Try again. Host
  failed → the chat tab's Retry. None is a dead end.
- [x] **Not applicable: multi-step progress.** The T3 Connect steps are a numbered
  list. Each has its own copy action, and none is a wizard.
- [x] **Destructive actions confirm.** Revoke and Restart chat host confirm inline,
  Keep is focused, and Escape keeps. Cancel code is not confirmed: a new code is
  one click away.

### States

- [x] **Each control's states are covered.** Default, focus, active, loading
  (Saving… / Making a code… / revoking, with a 300 ms spinner delay), disabled
  (aria-disabled Pair with its reason), error, success, empty (no phones; no
  address) and skeleton (first read).
- [x] **Focus is visible.** Buttons keep the browser focus ring and the field uses
  the shared focus ring. Only status lines that take focus to be read out drop the
  outline (`tabIndex -1`). Check the rendering in S5.
- [x] **Errors show colour, icon and text.** `PhoneStatusText` always draws an icon
  beside the sentence, and danger uses `role=alert`.
- [x] **The empty list explains itself.** "No phones paired yet. Pairing codes
  appear above."
- [x] **Loading prevents duplicate input.** Save is disabled while saving. Pair is
  aria-disabled while making a code. Confirm is disabled while revoking. The
  segmented control is busy while saving. Pairing checks never overlap.

### Feedback

- [x] **Every action is acknowledged immediately.** The state changes at once, and
  a spinner follows after 300 ms.
- [x] **Success and failure look different.** Each has its own tone, icon and role.
- [x] **Feedback fits the action.** "Copied" lasts 2 s. Revoke announces and moves
  focus. Pairing focuses "Phone paired." and highlights the row for 3 s.
- [x] **Long operations show their state.** The code countdown announces each
  minute and shows "Expires soon" under 60 s. The T3 Connect check shows
  "Checking T3 Connect…" until the refresh event.

### Affordances

- [x] **Controls look like controls.** All are buttons or links in the shared
  Settings tiers, and nothing else looks clickable.
- [x] **Disabled looks different.** It uses opacity and `cursor-not-allowed`, and
  the reason text means colour is not the only signal.
- [x] **Not applicable:** dragging.

### Motion

- [x] **The only motion is the spinner.** It uses `motion-safe:animate-spin`, so
  reduced motion is respected. No transition holds up the user.

### Microcopy

- [x] **Buttons name their action.** Save, Show pairing code, Cancel code, Revoke
  <name>, Restart chat host, Check again, Retry, Copy: <step>.
- [x] **Errors say what happened and what to do next.** Every failure code maps to
  a sentence ending in its next step. An unknown code still says "Try again".
- [x] **Placeholders are only hints.** The field is labelled "Phone address", and
  its placeholder is an example.
- [x] **Confirmations name the outcome.** "Revoke this phone? It will need a new
  code to connect again." and "Restart the chat host? Running chat turns and
  pending approvals end."

### Accessibility

- [x] **Everything works by keyboard.** The radiogroup uses arrow keys. Escape in a
  confirm strip keeps it and leaves Settings open.
- [x] **Focus order follows reading order.** After an action, focus goes to the
  outcome line, the next Revoke, the verdict, or the host action.
- [x] **Timed code.** The code cannot be extended, because the T3 server fixes its
  lifetime at 5 minutes. Show a new code is one click, minutes are announced, and
  checks pause while the page is hidden.
- [x] **Labels.** The QR has alt text, Revoke and Copy buttons are named, the list
  is labelled by its heading, and the host block is a group named "Chat host".

### Credentials

- [x] **The pairing link never leaves the QR image.** It is not in the DOM, not in a
  log and not behind a copy-link button. `PhonePairingCode.test.tsx` checks the
  page HTML for this.
