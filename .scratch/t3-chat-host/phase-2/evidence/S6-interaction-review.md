# S6 interaction review: settings default host, composer host, End

Skill: interaction-design (state table, then its Interaction Review Checklist) and
plan §9's checklist. Built to LLD revision 3, "Interaction states".

## Critique of what was there

- Composer: one Start, always a terminal. No host, no pending, no in-place failure:
  a refused launch was a toast after the composer closed (protect-the-work: draft lost).
- Settings > Conversations: prompt and auto-close only; nothing said where a
  Conversation runs.
- A hosted chat could not be ended from Ticketry (agent-chat.md promised End in S6).

## State table (one component test each)

| Surface | State | Test |
| --- | --- | --- |
| Composer host | Default (Terminal) / Default (Chat), failed read = Terminal | ConversationComposer.test.tsx |
| Composer host | Terminal / Chat chosen, arrows move | ConversationComposer.test.tsx |
| Composer host | Chat unavailable note (aria-describedby) | ConversationComposer.test.tsx |
| Composer host | Pending ("Starting…", Start disabled, draft read-only) | ConversationComposer.test.tsx |
| Composer host | Timed out (30 s): note, Start stays disabled until settled | ConversationComposer.test.tsx |
| Composer host | Refused (client and server): alert, focus, draft kept, Start in a terminal instead | ConversationComposer.test.tsx |
| Composer host | Launched: closes | ConversationComposer.test.tsx |
| Composer host | Refused after close: notice | ConversationComposer.test.tsx |
| Composer host | Hidden (no gate): terminal only | ConversationComposer.test.tsx |
| Composer host | D-16 preset Chat; Terminal default launches at once | ConversationComposer.test.tsx |
| Settings default host | Loading / Saved (old row = Terminal) / Saved Chat | InstantSettingsPanel.test.tsx |
| Settings default host | Saving (spinner after 300 ms) / Save failed + Retry | InstantSettingsPanel.test.tsx |
| Settings default host | Load failed + Retry / Chat unavailable note / Hidden | InstantSettingsPanel.test.tsx |
| End (row) | Idle / Confirming / Keep-Escape / Ending… / Not ended + Retry | EndChatControl.test.tsx; keyboard in @case-agent-chat-end |

## Interaction Review Checklist

- Flows: happy paths clear; every refusal offers "Start in a terminal instead" or
  Retry; no dead end; End asks before acting (destructive exit warns). Pass.
- States: all rows built and tested; loading prevents duplicate launches (Start
  disabled through Pending and Timed out); errors use "!" + text + colour. Pass.
- Feedback: Start, segment and End change at once; settings spinner after 300 ms;
  30 s timeout message for a slow host. Pass.
- Affordances: segments and buttons bordered; disabled = opacity + not-allowed. Pass.
- Motion: only spinners, `motion-safe:animate-spin`. Pass.
- Microcopy: verbs (Start, Retry, End chat, Keep, Start in a terminal instead);
  errors say what failed and what stays. Pass.
- Accessibility: found by e2e and fixed: a save, or a chat start, disabled the
  control the user had just used, dropping focus to the page. Busy controls now use
  aria-disabled and ignore input, so focus stays (SegmentedControl `busy`, Start).
  Radiogroup with arrows; notes via aria-describedby; alerts focused;
  Escape restores the opener. End is reached with Tab like Rename (keymap lets
  Enter/Space through on data-conversation-end); e2e drives it by keyboard.
  GAP: the 30 s timeout is fixed (cannot be extended), but the request stays open
  and still resolves.

## Plan §9 checklist (chat tab rows touched by S6)

- Loading prevents duplicate launches: yes. Non-live states readable by a screen
  reader: refusal and End failure are role=alert with the reason. Focus into the
  new chat on launch: by the chat view's own focus once live (no tab focus).
