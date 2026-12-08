# Phase 5 results: pinned t3 download on first use

2026-12-08. LLD: `.scratch/t3-chat-host/phase-5/LLD.html` rev 2. The LLD places this file at
`docs/plans/2026-12-07-t3-chat-host-phase0/phase5-results.md`; it is here, beside the LLD,
as the task asked.

## S5: page slices (UI)

Built: the install row (`chatHostInstall.ts`), its copy (`chatHostInstallCopy.ts`), the
Settings > Conversations **Chat host** panel, the progress bar, the composer note, the
install action button, the host line, and install states on the hosted chat tab body and
Settings > Phone. Chat is offered only once the install status is read and the Mac runs
macOS 14 or later (`useChatOffered` / `readChatOffered`, D-46), including the composer,
Default host and the no-prompt Instant entry. The managed host copy (D-51) adds
`executableChanged` and a managed `spawnFailed`, and only an external host names
`TICKETRY_T3_EXECUTABLE`.

Backend behaviours handled:
- Status reads `checking` until startup decides, and the page re-reads every 1.5 s (at
  most 40 times), because a refused launch emits no event. Commands answering busy
  meanwhile show the inline "An install is already running." line.
- `subscribe` sends nothing if its first read fails, so the page always reads the status
  explicitly after subscribing. A late read never overwrites a newer event.
- A reinstall whose download fails keeps the supervisor hold. The page shows the failure
  and Retry; the host line is hidden until installed.
- A launch with only a development file starts no host after an install until relaunch.
  The page shows installed, and the host line shows whatever host status the desktop
  reports. The relaunch need is recorded in `startup-and-service-health.md`. No page
  copy names it (open question below).

### Interaction-design checklist outcomes (the LLD's seven)

All seven pass. Each one, with what was checked, is in
`.scratch/t3-chat-host/phase-5/evidence/UI-interaction-review.md` section 3:

1. Progress over 1 s: bytes while downloading, files while unpacking, an indeterminate bar
   while checking. Pass.
2. Errors carry an icon, text and colour, plus what happened, the next step and a button.
   Pass.
3. Download, Cancel and Resume swap in place, and Retry keeps focus. Pass.
4. role=status, and a progressbar with aria-valuenow and aria-valuetext. No motion under
   reduced motion. Pass.
5. Nothing is shown disabled without a reason. Pass.
6. When a control disappears, focus moves to the status region, then to Retry or the
   primary button, never to the body. Pass.
7. Each refusal shows an inline role=alert line by its button. Pass.

### Overhaul cases

Cases 931 to 935 are in `studio/src/test/overhaulChatHostInstallAcceptance.test.tsx`. They
are registered in the gate and in the matrix, and 926 to 930 stay reserved for Phase 3.

### Gates

Run on 2026-12-08 against 432ed90c plus these changes (and another agent's concurrent Phase 3 work in the same tree).

- `bun run typecheck`: pass.
- `bun run --cwd studio build`: pass.
- `graphql:drift`: deterministic and drift-free.
- `bun run --cwd studio test:e2e:features --check`: no violations.
- vitest (`--no-file-parallelism`, whole studio): 2604 passed, 10 failed. Six of the failures are the known baseline (authoredOrderByContract, editionSeamContract, WorktreeBlock ×2, statusStreamFeed ×2). featureMapContract was then fixed (47/47). runHostChipModel, overhaulGateAcceptance and overhaulTaskStageSkillWarning [overhaul-820] pass when run alone, so they are load flakes. All new Phase 5 files pass: chatHostInstall (10), chatHostInstallCopy, ChatHostDownloadProgress, ChatHostInstallPanel (14), InstantSettingsPanel (17), ConversationComposerInstall (6) and overhaul 931 to 935 (5).
- Browser e2e: the five new cases pass (10/10 with onboarding). Full suites: agent-chat 24/24, conversations 26/26, startup-and-service-health 11/11 and agent-launch 62/62 (counts include each case's onboarding setup); settings 36 passed, 2 failed: one case's onboarding setup failed (`issue-name` not found, outside Phase 5 code), which kept `@case-settings-global-mcp-connection-check` from running; a rerun of that case alone passed (2/2). The runner marks the runs "invalidated" ("Revision inputs changed during browser execution") because another agent was editing the tree during the run; no test failed.
- No Rust changed, so no Rust tests were run.

### Deviations

- The external copy is one sentence for both sources, because the payload cannot tell the
  override from the development file.
- writeFailed copy names the folder but no path or OS reason, because the payload has
  neither.
- `chatHostDownloadLabel(bytes)` is a function rather than the constant
  `CHAT_HOST_DOWNLOAD_LABEL`, because the size comes from the payload.
- Files outside the LLD list were touched:
  - `ChatStateIcon.tsx` gained a warning kind, for notOwned.
  - `PhoneUnavailable.tsx`, `PhoneHostBlock.tsx` and `phoneAccessFixture.ts` changed so
    that the Phone panel shows install states and their button.
- The composer install cases are in a new `ConversationComposerInstall.test.tsx`, because
  `ConversationComposer.test.tsx` is already over 500 lines.

### Open questions

- Managed host-unknown offers **Restart chat host**, per LLD row 316. This reverses the
  Phase 2 rule that an unknown host is never restarted from the page. Should it stay?
- Ticket runs use Phase 3 S6's caret, which is offered whenever the host is not Off.
  The caret does not read the install state. A damaged install (host failed with
  executableChanged) still shows **Run in chat** with the host's note. The run-host files
  were left alone, as asked.
- A development-file launch that installs the chat host needs a relaunch before the
  host starts, and the page does not say so. Should the installed line say so?

## S7: packaged acceptance

Not run. This is a manual gate on a packaged build.
