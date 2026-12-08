# S6 interaction review: per-run host override on desktop

Skill: `interaction-design` (critique, state table, build, review checklist).
Surfaces: Run item and Run now in the ticket toolbar, and the host menu that
their caret opens. LLD rev 3 S6, D-22, U-26, AC-12. Builds on S5 (cc67f358).

## 1. Critique of what is there (after S5)

| Surface | Finding | Principle | Fix in S6 |
| --- | --- | --- | --- |
| Run item (`NormalRunAction.tsx`) | The chip says where a plain Run goes, but the only way to run once somewhere else is to change Settings or to be refused and press 'Run in terminal'. Running one ticket on Chat when the default is Terminal is impossible without changing the default for everything. | Autonomy, defaults that are easy to override | Split button: the main part keeps the default; a caret opens 'Run in terminal' / 'Run in chat' for this one run. |
| Run now (`RunNowAction.tsx`) | Same gap, and no chip at all, so the host is invisible. | Visibility, consistency with Run item | Same caret and menu; the menu marks the stored default '(default)'. No chip added (LLD does not ask for one; see open points). |
| Run item while launching | The label stays 'Run' with `disabled` and a wait cursor. A native `disabled` button drops keyboard focus to the page body mid-launch; a person who launched from the keyboard loses their place. | Feedback, focus not lost (WCAG 2.4.3) | 'Starting…' label, `aria-busy`, both parts `aria-disabled` (still focusable) and the click ignored. |
| Run now while launching | 'Running now…' is good, but the same native `disabled` focus loss applies. | Focus | `aria-disabled` instead of `disabled`; caret held. |
| A Chat choice when Chat cannot run | Nothing yet; a naive menu would let a person choose Chat while the host is down and be refused a second later. | Constraints (prevent, not recover) | 'Run in chat' stays in the menu, focusable, `aria-disabled`, with its reason visible beneath it. |
| Browser | There is never a chat host (browserAgentChat publishes Off), so a caret there would offer a choice that always fails. | Constraints, honest affordance | No caret in the browser; Run item keeps the 'Terminal' chip, Run now stays plain (D-22). |

## 2. State table (as built)

| Surface | State | What the person sees | Trigger | Leaves when |
| --- | --- | --- | --- | --- |
| Run item (desktop) | Default | Split button: main part 'Run' + chip + shortcut, a 1px rule, a caret (chevron; name 'Choose where to run', `aria-haspopup=menu`, `aria-expanded=false`) | Launch binding for the state, chat host installed | Hover, focus, press |
| Run item / Run now | Hover | Main part and caret fill separately (`hover:bg-pane-title`); chip unchanged | Pointer over a part | Pointer leaves |
| Run item / Run now | Focus | Each part its own 2px inset ring (`focus-visible:ring-2`); Tab: main part, then caret | Keyboard | Blur |
| Run item / Run now | Pressed | Pressed fill on the part pressed (`active:bg-pane-border`); caret keeps the fill and `aria-expanded=true` while the menu is open | Pointer down, Enter, Space | Release / menu closes |
| Run item | Loading | 'Starting…', `aria-busy`, both parts `aria-disabled` (focusable, click ignored, wait cursor), shortcut badge hidden, menu closed | A launch started | Started or refused |
| Run now | Loading | 'Running now…', `aria-busy`, caret `aria-disabled`, menu closed | Run now started | Done or refused |
| Run item | Chip loading | Chip '…' ('Loading default host'); caret offered; nothing marked '(default)' | Default-host read loading | Loaded |
| Run item | Chip failed | No chip; caret still offered; nothing marked '(default)' | Default-host read failed | Refetch |
| Run item / Run now (desktop) | No chat host installed | Plain button in the same frame, no caret (Run item: no chip) | Chat status Off or a build without chat | Host installed |
| Run item (browser) | Terminal only | 'Terminal' chip, no caret | Browser | — |
| Run now (browser) | Plain | 'Run now', no chip, no caret | Browser | — |
| Host menu | Open | `role=menu` named '<Run item|Run now>: where to run'; 'Run in terminal', 'Run in chat'; the stored default reads '(default)'; focus on the first item (Up on the caret: the last) | Caret press, Down or Alt+Down; Up | Choice, Escape, Tab, press outside, launch pending |
| Host menu item | Hover / focus | Item fill; focus follows Up/Down (wrapping), Home/End; 2px ring when keyboard-focused | Pointer, arrows | Moves away |
| Host menu item | Pressed | Menu closes, focus to the caret, launch starts with that host (sent explicitly even when it is the default) | Click, Enter, Space | — |
| Host menu item | Unavailable: chat starting / down | 'Run in chat' muted, not-allowed cursor, `aria-disabled`, visible note 'Chat host is starting…' or 'Chat host is not running' (attention colour + text) as its `aria-describedby`; focusable; Enter/Space/click do nothing and the menu stays open | Host installed, state starting / unreachable / failed / versionMismatch | Ready |
| Host menu | Closed by Escape or Tab | Menu closes, focus on the caret, nothing launched | Escape, Tab | — |
| Host menu | Closed by a press outside | Menu closes, focus stays where the press put it | mousedown outside | — |
| Run item / Run now | Success, errors | Unchanged from S5: 'Agent run started.' and the run's tab; chat refusal toasts with their ways out. A Chat choice that races the menu check gets S5's 'Chat host is not running.' toast with Retry (same host) and Run in terminal | Launch returned / refused | — |

## 3. Decisions taken while building

- Folder: the LLD names `features/agents/launch-host/RunHostMenu.tsx`, but S5
  put the chip in `features/agents/run-host/`. One concept, one folder: the
  menu, the shared split button and the override model live in `run-host/`.
- The caret has its own rule (`runHostOverrideFor`), not the chip's: it stays
  through a failed default read, which only drops the '(default)' mark.
- `unknown` chat status (the host not yet heard from) leaves 'Run in chat'
  choosable and lets Rust decide, as the composer does
  (`ConversationComposer.tsx`: `hostState !== "ready" && hostState !== "unknown"`).
  `starting` reads 'Chat host is starting…'; unreachable, failed and
  versionMismatch read 'Chat host is not running'.
- A menu choice always sends its host (`terminal` or `t3_thread`), even the
  default: it is the person's explicit choice. The main part, Meta+Enter and R
  still send no host. No `$defaultHost` variable; `run_now`'s existing
  optional `$host: String` and the desktop command's `host` carry it, both
  parsed by `RunHostKind::parse`, which accepts `t3_thread`. No Rust changed.
- One split-button frame (`RunSplitButton`) serves Run item and Run now, so
  every hover/focus/pressed/loading row is built once.
- Focus rings are 2px inset, as the LLD's table asks, though older toolbar
  controls use 1px.
- Tab inside the menu returns focus to the caret (LLD), instead of moving on.
- Run now's moved-but-not-started Retry now keeps the chosen host
  (`RunNowAgain.host`); before S6 it always resolved the default.
- The menu is `role=menu` in the page (not a portal), so the native terminal
  view's overlay selector (`WEBVIEW_OVERLAY_SELECTOR`) already lifts it above
  a native libghostty view.

## 4. Review checklist (run after the build)

| Check | Result |
| --- | --- |
| Every state in section 2 is built | Yes. Vitest: `RunHostMenu.test.tsx` (10), `RunSplitButton.test.tsx` (3), `runHostOverrideModel.test.ts` (4), `NormalRunAction.test.tsx` (4), `RunNowAction.test.tsx` (4), `runNowChatRefusal.test.ts` (+1). Browser: `@case-launch-run-item-browser-terminal`, `@case-launch-run-now-browser-plain`. |
| Happy path clear; all branches designed | Main part = default; menu = one-run override; unavailable Chat explains itself; a race falls to S5's refusal toasts, which all have a way out. |
| Feedback within 100 ms | Menu opens and focus moves synchronously; a choice flips the label to 'Starting…' / 'Running now…' at once. |
| Loading prevents duplicate input | Both parts ignore presses while pending; the existing in-flight guard stays. |
| Error = colour + icon + text | The unavailable note is text plus attention colour plus a muted, not-allowed item; refusals keep S5's icon toasts. |
| Focus visible, keyboard reachable | Each part and each item has a 2px ring; caret, menu and items are fully keyboard driven; Escape and Tab return focus to the caret; pending parts stay focusable. |
| Disabled explains why | 'Run in chat' carries its reason, visible and as its description. |
| Affordance | Chevron caret, 1px rule and separate hover fills mark two targets. |
| Words match behaviour | 'Run in terminal' / 'Run in chat' say what happens; '(default)' marks what the main part would do. |
| Screen-reader names | Main part keeps 'Run item' / 'Run now' (chip as description); caret 'Choose where to run'; menu '<action>: where to run'; items 'Run in terminal (default)' etc., with the note as description, not part of the name. |
| Motion | None added; nothing animates. |
| Fitts | The caret is 28px tall and about 24px wide, smaller than the main part, as a secondary action should be. It is below the 32px mouse-target guideline (see open points). |

## 5. Deviations and open points

- Folder `run-host/` instead of the LLD's `launch-host/` (above).
- The desktop menu has no browser case (U-26); its proof is Vitest only. No
  live desktop walkthrough was done (no live t3 in this session).
- Run now on desktop shows no host chip, so the default host is visible only
  in the menu. Open question: should Run now carry the same chip as Run item?
- The caret is narrower than 32px. Open question: widen it, at the cost of
  toolbar room?
- Alt+Down opens the menu from the caret only, not from the main part.

## 6. S5 review fixes folded into S6 (p3s5 #2 and #0, frontend part)

| Surface | State | What the person sees | Trigger | Leaves when |
| --- | --- | --- | --- | --- |
| Chicklet 'Run in terminal' | Pressed, launch accepted | 'Starting…', then 'Agent run started.'; the failed attempt is dismissed (`dismiss_automation_attempt`) and the chicklet leaves, so its Retry can never start a chat run over the terminal agent | Press | — |
| Chicklet 'Run in terminal' | Launch refused | The refusal toast with its ways out; the chicklet and its Retry stay | Terminal launch refused | Action |
| Chicklet 'Run in terminal' | Launched, dismissal failed | 'Agent run started.' plus an error toast: the failed launch could not be cleared and its Retry would replace this run | Dismiss refused | Dismiss |
| Chicklet | Folder not a checkout | Title 'Chat runs need a git checkout for this ticket.'; 'Run in terminal' only, never Retry | `chat_folder_not_a_checkout` | Run in terminal |
| Chicklet | Several failed attempts | Retry retries only attempts whose own refusal allows it | Mixed codes | — |
| Toasts and chicklet title | `module_folder_unusable` | "The module's folder is missing or cannot be used. Check its folder, then try again." (module-neutral: the module shell and terminal panel raise the same code) instead of the code | That refusal | — |

- The dismissal path already existed (`dismiss_automation_attempt`, Rust
  `attempt_commands::dismiss`); no public mutation was added. Its projection
  has no dismissal field, so the new writer drops the lineage from the holding,
  and the stream feed now drops a lineage on `automation_attempt_dismissed`
  (before, it upserted it as still failed until the next snapshot).
- `chat_folder_not_a_checkout` is the coordinator's provisional name for the
  backend's new code; if the final name differs, change it in
  `launchFailure.ts` and `chatRefusal.ts`.
- An `Error` whose message is a bare known code now reads as its sentence.
- Proof: `AutomationFailureChicklet.test.tsx` (+5, four failed before the
  fix), `statusDeliveryFacts.test.ts` (+1), `launchFailure.test.ts` (updated).

