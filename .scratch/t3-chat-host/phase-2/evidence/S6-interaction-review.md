# S6 interaction review: settings default host, composer host, End

Skill: interaction-design (state table, then its Interaction Review Checklist) and
plan §9's checklist. Built to LLD revision 3, "Interaction states".

## Critique of what was there

- Composer: one Start, always a terminal. No host, no pending, no in-place failure:
  a refused launch was a toast after the composer closed (protect-the-work: draft lost).
- Settings > Conversations: prompt and auto-close only; nothing said where a
  Conversation runs.
- A hosted chat could not be ended from Ticketry (agent-chat.md promised End in S6).

## Review fixes (2026-12-08, review of fc8adb51)

Critique of the shipped S6, against the principles each finding breaks:

- Protect the user's work / constraints: an open chat start lived in the composer's
  own state, so closing mid-start and reopening showed the sent prompt with Start
  live (a second chat), and a success after close left the sent prompt as a draft.
- Error recovery honesty: every thrown error offered "Start in a terminal
  instead", including failures after the chat run existed (two agents).
- Affordance under the real input: on WKWebView a mouse press does not focus a
  button, so the End confirm's blur closed it before End chat / Keep got the click.
- Defaults: Default resolved to Terminal while the saved setting was still loading.
- Feedback truth: End reported "Not ended" when only the refetch after a committed
  end failed.
- Keyboard: the global capture keymap took arrows from the composer's radiogroup;
  Ending… and Not ended dropped focus to the page, and the next arrow unmounted
  the failure; the agent select used native `disabled`, dropping focus.
- Protect the work (timeout): the draft became editable after the timeout though
  nothing could send the edit, and a late success discarded it.

## State table (one test each; R = added or changed by the review fixes)

| Surface | State | Behaviour | Test |
| --- | --- | --- | --- |
| Composer host | Default (Terminal) / Default (Chat); failed read = Terminal | names the saved host | ConversationComposer.test.tsx |
| Composer host | R Default, setting still loading | reads "Default"; Start and Cmd+Enter held (`aria-disabled`, `aria-busy`, title "Reading the default host…"); a Terminal or Chat choice starts at once | ConversationComposer.test.tsx |
| Composer host | Terminal / Chat chosen, arrows move | R arrows, Home, End reach the radiogroup under the production keymap; row selection untouched | ConversationComposer.test.tsx; overhaulConversationComposerAcceptance.test.tsx; @case-conversation-composer-chat-refused |
| Composer host | Chat unavailable note (aria-describedby) | Chat stays choosable | ConversationComposer.test.tsx |
| Composer chat start | Pending | "Starting…"; Start, segments, R agent select all `aria-disabled` (focus kept, select changes ignored); R draft read-only | ConversationComposer.test.tsx |
| Composer chat start | Timed out (30 s) | note; Start held until settled; R draft read-only (decision below) | ConversationComposer.test.tsx |
| Composer chat start | R Closed while Pending / Timed out, reopened | state kept in `conversationComposerStore.chatLaunch`: reopened composer shows Starting… (or the note) with the start's host and agent, draft read-only, Start held; Escape never blocked | ConversationComposer.test.tsx |
| Composer chat start | Refused before any write (client not-Ready, chat_host_unavailable, chat_launch_rejected, validation codes) | alert, focused, draft kept, "Start in a terminal instead" | ConversationComposer.test.tsx; chatConversationLaunch.test.ts; @case-conversation-composer-chat-refused |
| Composer chat start | R Unconfirmed (chat_launch_failed, transport or unknown error) | focused status notice "…The chat may still have started: check Conversations before starting it again."; no terminal offer; draft kept; Start available (decision below) | ConversationComposer.test.tsx; chatConversationLaunch.test.ts |
| Composer chat start | Launched | closes, draft cleared; R a failed list refresh after create is logged, still Launched | ConversationComposer.test.tsx; chatConversationTransport.test.ts |
| Composer chat start | R Launched after close | stored draft cleared; the composer open at that moment (if any) closes | ConversationComposer.test.tsx |
| Composer chat start | Refused after close / R Unconfirmed after close | notice "Conversation did not start" / "Conversation may have started" | ConversationComposer.test.tsx |
| Composer chat start | Module folder missing | folder gate (modal) first; launch on save. Not marked in flight: the gate has no cancel callback, and as a modal it keeps Start out of reach while open | (existing PlanFeature coverage) |
| Composer | Hidden (no gate): terminal only | | ConversationComposer.test.tsx |
| Composer | D-16 preset Chat; Terminal default launches at once | | ConversationComposer.test.tsx |
| Settings default host | Loading / Saved (old row = Terminal) / Saved Chat | unchanged | InstantSettingsPanel.test.tsx |
| Settings default host | Saving (spinner after 300 ms) / Save failed + Retry | unchanged | InstantSettingsPanel.test.tsx |
| Settings default host | Load failed + Retry / Chat unavailable note / Hidden | unchanged | InstantSettingsPanel.test.tsx |
| End (row) | Idle / Confirming / Keep-Escape | R a mouse press inside the confirm keeps focus (`mousedown` cancelled), so WebKit's unfocused press cannot close it first | EndChatControl.test.tsx (WebKit press: relatedTarget null and row); @case-agent-chat-end |
| End (row) | R Ending… | an `aria-disabled`, `aria-busy` button that takes the keyboard from End chat | EndChatControl.test.tsx |
| End (row) | R Ended | the mutation's `status`/`endedAt` written into cached InstantRunTickets rows; a failed re-read after it is logged, never "Not ended" | chatConversationTransport.test.ts; @case-agent-chat-end |
| End (row) | R Not ended + Retry | only when `update_agent_run` fails; Retry focused; kept per run (`endChatFailures`), so arrows away leave it on the row, unselected rows included, until Retry ends it | EndChatControl.test.tsx; @case-agent-chat-end |

### Decisions

- **I: the draft is read-only for the whole open request** (Pending and Timed out),
  not editable-then-preserved. The open request is sending exactly that text; an
  edit could not be sent until it settles, and keeping an edited draft beside a chat
  that then opens with the old wording makes two versions of one message. Read-only
  still allows select and copy, and the timeout note says the composer closes if
  the chat starts or shows why not, after which the draft is editable again
  (Refused / Unconfirmed). Protect-the-work holds: nothing typed is ever discarded,
  because nothing can be typed while it would be.
- **B: after Unconfirmed, Start is available again.** The request has settled, so
  nothing will release a hold; holding Start would be a dead end. The notice takes
  focus and says to check Conversations first, the lists are refreshed (non-fatally)
  so a chat that did start appears as a row, and no terminal is offered.

## Interaction Review Checklist

- Flows: happy paths clear; a refusal known to precede any write offers "Start in
  a terminal instead"; a failure that may follow the write says the chat may have
  started and offers no second agent; End failures offer Retry; no dead end (the
  module-folder gate is the one start not marked in flight: modal, no cancel hook).
  End asks before acting (destructive exit warns). Closing mid-start is allowed
  and loses nothing: the start and its outcome follow the store. Pass.
- States: all rows built and tested; loading prevents duplicate launches (Start
  held through Pending and Timed out, across close and reopen, and while the
  default host is unread); errors use "!" + text + colour; Unconfirmed uses the
  attention colour + "!" + text. Pass.
- Feedback: Start, segment and End change at once; settings spinner after 300 ms;
  30 s timeout message for a slow host. Success and failure are told apart by
  what the server committed: a committed end is Ended even if the re-read fails,
  a created chat is Launched even if the refresh fails. Pass.
- Affordances: segments and buttons bordered; disabled = opacity + not-allowed
  (now on the busy agent select too). The End confirm works with a pointer under
  WebKit (WKWebView), not only by keyboard and in Chromium. Pass.
- Motion: only spinners, `motion-safe:animate-spin`. Pass.
- Microcopy: verbs (Start, Retry, End chat, Keep, Start in a terminal instead);
  errors say what failed and what stays. Pass.
- Accessibility: found by e2e and fixed: a save, or a chat start, disabled the
  control the user had just used, dropping focus to the page. Busy controls now use
  aria-disabled and ignore input, so focus stays (SegmentedControl `busy`, Start).
  The agent select now does the same (it was natively disabled). Radiogroup with
  arrows, which the global keymap now lets through on any `[role="radiogroup"]`
  (it took them before, outside dialogs); notes via aria-describedby; alerts and
  status notices focused; Escape restores the opener. End is reached with Tab like
  Rename (keymap lets Enter/Space through on data-conversation-end); Ending… holds
  the keyboard and a refusal focuses Retry; the refusal survives arrows away.
  GAP: the 30 s timeout is fixed (cannot be extended), but the request stays open
  and still resolves.

## Plan §9 checklist (chat tab rows touched by S6)

- Loading prevents duplicate launches: yes. Non-live states readable by a screen
  reader: refusal and End failure are role=alert with the reason. Focus into the
  new chat on launch: by the chat view's own focus once live (no tab focus).
