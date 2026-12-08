# Phase 5 S5: chat host install UI, interaction review

2026-12-08. The interaction-design skill was applied to the Phase 5 page slices from
`.scratch/t3-chat-host/phase-5/LLD.html` rev 2 (UI state table, D-43 to D-46, D-51,
D-52). The order was: critique the current surfaces, write the state table, build, then
run the review checklist. The checklist outcomes are at the end of this file and in
`.scratch/t3-chat-host/phase-5/phase5-results.md`.

## 1. Critique of what is there (before Phase 5)

| Surface | Principle | Problem | Fix in this slice |
| --- | --- | --- | --- |
| Settings > Conversations, Default host note | Feedback: what, why, next step | "Chat host is not running. When a chat cannot start, you can start it in a terminal instead." It says what happened but not why, and gives no way to fix it. In a packaged build the only fix is an environment variable. | A Chat host panel sits under the control. The note points to it ("Download it below") whenever an install is the fix. |
| Composer host choice | Feedback, Anticipation | "Chat host is not running" in attention colour, with no action. Choosing Chat leads nowhere. | The note becomes the install's own sentence and its main button, or a progress line. When the download failed, it offers Retry and Open Settings. |
| Hosted chat tab body | Error recovery, Readability | Off and host-unknown tell the user to "Set TICKETRY_T3_EXECUTABLE", which no packaged user can act on. | The install state comes first and has a button. Managed host copy names no variable; only an external source keeps today's text. |
| Settings > Phone (Phase 4) | Consistency | notConfigured falls back to the host-off sentence, which names the variable. | It shows the same install note and Download action as the tab body. |
| All surfaces | Visibility | Nothing says whether T3 is present, being fetched or broken. A 150 MB transfer with no progress would look like a hang. | A determinate bar shows bytes while downloading and files while unpacking. An indeterminate bar shows the check. |
| All surfaces | Autonomy | Choosing Chat must not commit anyone to a large download without saying so. | Nothing downloads without a click, and every download button states its size. |
| All surfaces on macOS 13 | Constraints | Chat is offered there, but can never work. | Chat is not offered anywhere. A saved Default of Chat resolves to Terminal. |
| Progress widget | Consistency | The app update already has a bar and wording (`UpdateDownloadProgress.tsx`). | The chat host bar copies its markup, its "— 58.1 of 150.2 MB" wording and its colours. |

## 2. State table (as built)

"Main action" is the first button. Download, Resume and Cancel are one button element
whose label and handler change in place, so the keyboard stays on it.

### Chat host panel (Settings > Conversations, desktop only)

| State | Visible text (role) | Buttons | Focus rule | Leaves when |
| --- | --- | --- | --- | --- |
| no install member (browser) | panel not rendered | none | n/a | never |
| unsupported | panel and Default host hidden | none | n/a | never on that Mac |
| status not read yet | nothing for 1 s, then "Checking the chat host…" (status) | none | none | first status |
| checking | same as above; re-read every 1.5 s, up to 40 times, because a refused launch emits no event | none | none | installed or damaged (or a refusal state) |
| external | "Chat host: a T3 build that Ticketry does not manage, named by TICKETRY_T3_EXECUTABLE or the development endpoint file (TICKETRY_AGENT_CHAT_DEV)." Then the host line. | host line's Retry / Check again | n/a | next launch |
| notOwned | warning icon, the not-owned sentence | none | n/a | next launch |
| notInstalled | "Chat runs in T3 Code 0.1.14, a one-time 150 MB download from GitHub." | **Download chat host (150 MB)**, Install from a file… | focus stays on the button that swaps to Cancel | click |
| paused | "Download paused: 58.1 of 150.2 MB." | **Resume download**, Install from a file… | same | click |
| downloaded, not installed | "T3 Code 0.1.14 is downloaded but not installed yet." | **Finish installing** | moves to the status region when the button disappears | click |
| updateNeeded | "This version of Ticketry needs T3 Code 0.1.15. You have 0.1.14. Chats started in 0.1.14 stay; new chats wait for the update." | **Download update (150 MB)** or **Resume download**, Install from a file… | as notInstalled | update installed |
| downloading | "Downloading chat host — 58.1 of 150.2 MB" + bar (bytes) | **Cancel** (same element as Download) | stays on the element | complete, cancel, failure |
| retrying | "Could not connect." / "Connection lost." + "Trying again shortly (retry 1 of 3)." Bar keeps its value. | **Cancel** | stays | transfer resumes, cancel, attempts used |
| verifying | "Checking the download…" + indeterminate bar (still under reduced motion) | none | the status region (tabIndex −1) when Cancel disappears | unpacking, failure |
| unpacking | "Installing — 1,204 of 3,169 files" + bar (files) | none | as verifying | installed, failure |
| installed | "Chat host installed (T3 Code 0.1.14)." then the host line: Starting…, "Chat host ready", the host failure with Retry, or (no host status after 5 s) "Ticketry could not reach the chat host. Restart it, or restart Ticketry." with **Restart chat host** | host line's own | the status region, then the host action if one appears | damaged |
| failed: offline / network / insecureRedirect | error icon. "Could not reach GitHub to download the chat host. Check the connection, then Retry. Behind a proxy or firewall? Download t3-0.1.14-darwin-arm64.tar.gz from github.com/pingdotgg/t3code/releases/tag/v0.1.14 in a browser, then install it from the file." (alert) | **Retry**, Install from a file… | status region, then Retry | Retry, file |
| failed: checksumMismatch / sizeMismatch | error icon. "The download was not the expected T3 Code 0.1.14, so Ticketry deleted it. Nothing from it was run." | **Retry** | same | Retry |
| failed: extractRefused / treeMismatch | error icon. "The download held files Ticketry does not install, so it was deleted. Nothing from it was run. Retry; if this happens again, the release has changed." | **Retry** | same | Retry |
| failed: releaseMissing | error icon. "GitHub no longer offers T3 Code 0.1.14. Update Ticketry, or install it from a file you already have." | **Install from a file…**, Retry | same | file, Retry |
| failed: diskFull | error icon. "Not enough space: the chat host needs 624 MB free and this disk has 120 MB. Free some space, then Retry." | **Retry** | same | Retry |
| failed: writeFailed | error icon. "Could not write the chat host into the chat-host/runtime folder of Ticketry's data directory. Check that the disk is writable, then Retry." | **Retry** | same | Retry |
| failed: wrongFile | error icon. "That file is not T3 Code 0.1.14 for this Mac. Choose t3-0.1.14-darwin-arm64.tar.gz." | **Install from a file…**, Download chat host (150 MB) or Resume download | same | file, download |
| damaged | error icon. "The installed chat host changed after it was checked, so Ticketry will not run it." | **Reinstall (150 MB)** | same | Reinstall |
| refused (any command) | the state stays; an inline alert line under the buttons: "Chat needs macOS 14 or later." / "This build uses a chat host Ticketry does not manage." / the not-owned sentence / "An install is already running." | unchanged | focus stays on the clicked button | the next state change |
| file chooser | native sheet filtered to .tar.gz; a cancel leaves the panel as it was | n/a | back on Install from a file… | file chosen or cancel |

### Default host control

| Condition | Note under the control |
| --- | --- |
| Chat not offered (unsupported, or no status read yet on desktop) | the control is hidden |
| install notInstalled, paused, updateNeeded, failed or damaged | "Chat needs the chat host. Download it below." ("Finish installing it below." once the download is complete). The choice is still saved. |
| otherwise | today's note when the host is not running |

### Composer host choice (resolved host Chat)

| Install state | Note | Buttons | Chat launch |
| --- | --- | --- | --- |
| notInstalled, paused, complete, updateNeeded, damaged | the panel's sentence (small) | the main action | refused with **Start in a terminal instead** |
| checking, downloading, retrying, verifying, unpacking | "Checking the chat host…", "Downloading chat host — 39%", "Trying again shortly", "Checking the download…", "Installing — 38%" (only the stable prefix is in the status region) | none | refused, same |
| failed | "Chat host download failed." (alert) | Retry, Open Settings | refused, same |
| notOwned | the not-owned sentence | none | refused, same |
| installed or external | today's host note | none | as today |
| unsupported | no host choice; Default Chat runs a terminal | n/a | terminal |

### Hosted chat tab body and Settings > Phone

The tab body shows every install state except installed and external instead of host
state. It never shows host copy or an environment variable. checking reads "Checking the
chat host…". downloading, retrying, verifying and unpacking show the progress note and its
bar. Every other state shows the panel's sentence and its main button. installed and
external fall through to the Phase 2 host states. Managed host-unknown reads "Ticketry
could not reach the chat host. Restart it, or restart Ticketry." with Restart chat host.
The Phone panel's host block and its notConfigured line use the same install note.

## 3. Review checklist outcomes

These are the LLD's seven required outcomes, checked on 2026-12-08 against the built
surfaces through component tests, overhaul cases 931 to 935 and the five browser cases.
No desktop screenshots were taken; the packaged flow is the S7 manual gate.

1. **Every operation over 1 s shows progress; downloads show bytes, unpacking shows
   files.** Pass. Downloading shows "58.1 of 150.2 MB" on a determinate bar, unpacking
   shows "1,204 of 3,169 files", and verifying shows an indeterminate bar. Retrying keeps
   the bar's last value. Checked by overhaul 931, `ChatHostInstallPanel.test.tsx` and
   `chatHostInstallCopy.test.ts`. Note: a click itself shows nothing until the next
   install event, which the desktop emits at once.
2. **Each error has an icon, text and colour, says what happened, why and the next step,
   and has a button for it.** Pass. Failed and damaged states use the error icon, the
   danger colour and `role=alert`, and have a Retry, Reinstall or Install from a file…
   button. notOwned uses the warning icon and has no button: its next step is to use the
   other window. The composer's failed note has a "!" glyph, the danger colour, Retry and
   Open Settings. No reason code is shown, and only external names
   `TICKETRY_T3_EXECUTABLE` (`chatTabStates.test.ts`, AC-14). Checked by overhaul 933 and
   `chatHostInstallCopy.test.ts`.
3. **Download, Cancel and Resume swap in place so focus stays on the same control; Retry
   keeps focus.** Pass. The main button is one element whose label and command change.
   Checked by overhaul 932, and by overhaul 933 for Retry to Cancel.
4. **Status text has role=status; the bar has role=progressbar with aria-valuenow and
   aria-valuetext; no motion under prefers-reduced-motion.** Pass. Errors use
   role=alert instead of status. The bar has no aria-valuenow when it is
   indeterminate. Its only animation is `motion-safe:animate-pulse`
   (`ChatHostDownloadProgress.test.tsx`).
5. **Nothing that is not offered is shown disabled without a reason.** Pass. No install
   button is ever rendered disabled; states without an action show no button. Before
   macOS 14, Default host, the panel and the composer's host choice are not rendered
   (overhaul 934).
6. **When a control disappears, focus moves to the panel's status region, then to Retry
   or the primary button; never to the document body.** Pass. Cancel → Verifying puts
   focus on the status region (tabIndex −1), and Failed then moves it to Retry. Focus is
   moved only when it was inside the panel. A cancelled file chooser returns focus to
   Install from a file… (`ChatHostInstallPanel.test.tsx`, overhaul 933).
7. **Every refusal (unsupported, external, notOwned, busy) shows as an inline role=alert
   line next to the button that caused it.** Pass. The line has one case per refusal, plus
   a `commandFailed` line when the command itself throws. It clears when the state changes
   (`ChatHostInstallPanel.test.tsx`). The composer and tab-body buttons
   (`ChatHostInstallAction`) show the same inline line.

Open question carried from the copy: managed host-unknown now offers **Restart chat host**
(LLD row 316), which reverses the Phase 2 rule that an unknown host is never restarted
from the page.

## 4. Deviations and open questions

- External copy is one sentence for both sources, because the status payload does not
  say whether the override or the development file is in use.
- writeFailed has no path or OS reason (the payload has none).
- `ChatStateIcon` gained a warning kind; `PhoneUnavailable`, `PhoneHostBlock` and
  `phoneAccessFixture` changed so that the Phone panel shows install states. These files
  are outside the LLD's file list.
- The download label helper is a function, `chatHostDownloadLabel(bytes)`, not the LLD's
  constant `CHAT_HOST_DOWNLOAD_LABEL`, because the size comes from the payload.
- Open question: whether to restart on managed host-unknown (see section 3).

## 5. Addendum: review fixes (2026-12-08)

A review found 17 problems in the UI above. Each change below gives the state before and
after it. Each behaviour fix has a vitest that failed before the fix; the red output is
kept with the review notes.

| # | Surface and state | Before | After |
|---|---|---|---|
| 5 | Run item chip and host menu, install not installed / unsupported / damaged / unread | A missing managed host reads `unknown`, never Off, so the chip said Chat and the caret offered **Run in chat**. A plain Run went to the terminal. | `chatHostMissing` hides the chip and the caret while the install status is unread or blocks chat. External and installed are unchanged; the browser branch is untouched. |
| 6 | Settings > Phone, first read said not set up | The panel did not read again after the install or after Ready, so it stayed on the host-off block until it was reopened. | It reads again when the install completes or the host turns Ready from a known state, and keeps the host block mounted while that read is out. |
| 7 | Composer, install status and saved default both unread | `wouldChat` was false for Default while the default was unread, so Cmd+Enter could start a terminal before a saved Chat default was known. | An unread default counts as Chat. Start waits (`aria-disabled`, "Checking the chat host…"). |
| 8, 12 | Composer note, tab body, Phone block, Settings host line: the clicked button unmounts | Focus fell to the document body. In the composer, Esc and Cmd+Enter stopped working. | `useInstallFocus` parks focus on the surface's status line (the composer's prompt), then moves it to the next state's button (Retry). Focus is never taken back once the person has typed or moved. |
| 9 | Every progress surface | Polite regions held the byte, file or percent text and re-announced every tick. The panel swapped `role` between status and alert on one node. | `LiveStatusText` keeps a status region and an alert region mounted. They hold only the stable prefix ("Downloading chat host", "Installing") or the error sentence; the numbers stay visible and on the bar. |
| 10 | Composer, download failed, **Open Settings** | Settings opened on Models. | Settings opens at Conversations (`openSettingsAt("instant")`). |
| 11 | Settings host line, managed `spawnFailed` | The copy said "Reinstall it from Settings > Conversations", but the panel offered only Retry. | The line offers **Reinstall…**, which asks first: "Reinstalling deletes the installed T3 Code 0.1.14 and downloads it again (150 MB)." **Reinstall (150 MB)** / **Keep it**. Keep it has focus first; Esc keeps it and returns focus to **Reinstall…**. |
| 13 | Retrying | "Trying again in 4 s" never counted down: the desktop sends Retrying once per wait. | "Trying again shortly (retry N of 3)." |
| 14 | Indeterminate bar | A third-width pulsing fill. After a full bar it looked like progress going backwards. | Full-width hatched stripes at low contrast, pulsing only under `motion-safe`. |
| 15 | Phone, warning install state (notOwned) | Drawn in the neutral information tone. | Drawn in the attention tone with the warning icon. |
| 16 | Default host note, download complete | "Download it below." | "Chat needs the chat host. Finish installing it below." |
| 0, 1 | Overhaul 931 and 935 | 931 never read the unpacking bar. 935 emitted four states without checking any of them. | 931 checks `aria-valuenow` 38 and the file count while unpacking. After each state, 935 checks the empty alert region, the absent Reinstall, the bar and the verifying text. |
| 2 | Refusal lines | No rendered test of `commandFailed` or the small button's refusal. | `ChatHostInstallPanel.test.tsx` covers commandFailed. `ConversationComposerInstall.test.tsx` covers the note's inline busy refusal, with focus kept on the button. |
| 3, 4 | Feature maps | settings.md cited the wrong test. agent-chat.md stated the Off and unknown rules without saying they apply only to an external host. | Both are corrected. |

### Review checklist, re-run

1. **Feedback within 100 ms; progress for waits over 1 s.** Pass, unchanged.
2. **Errors: icon, text and colour, plus what, why and next step.** Pass. The `spawnFailed`
   next step now exists on the page (#11). The Phone warning tone matches its icon (#15).
3. **Focus stays on swapped controls; a removed control never drops focus to the body.**
   Pass on all five surfaces, not just the panel (#8, #12). Tests check
   `document.activeElement`, not just "is not body".
4. **Live regions announce state changes, not ticks; errors come from a region that was
   already mounted.** Pass for the panel, the composer note, the Phone host block and the
   tab body while an install state is shown (#9). This deviates from LLD row 158 (whole
   sentence as the status): the sentence is still visible, but the status region holds
   only its stable prefix. Open deviation: when the tab body leaves the install states
   for a host state (Off, Starting), its `<p>` gains `role=status` in the same render as
   its new text. Host states keep the single status paragraph that the browser e2e
   suites read.
5. **No disabled control without a reason.** Pass. The Run item is plain, with no caret,
   while nothing is installed (#5). Start shows its wait reason in its title (#7).
6. **Copy is true.** Pass. Retrying no longer claims a countdown (#13), and the complete
   download is not called a download (#16).
7. **Destructive actions confirm.** Pass. The host line's Reinstall asks first and names
   the version and size. The safe choice has focus first.
8. **Reduced motion.** Pass. The only animation is still `motion-safe:animate-pulse`.

Deviation: `openSettings` keeps its signature, because footer buttons pass it the click
event. The new `openSettingsAt(section)` is the sectioned entry.

