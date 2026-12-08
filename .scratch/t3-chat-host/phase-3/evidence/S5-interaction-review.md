# S5 interaction review: ticket runs on Chat through the default host

Skill: `interaction-design` (critique, state table, build, review checklist).
Surfaces: Run item, Run now, toasts, the launch-failure chicklet, the
Settings default-host control, the ticket Chat tab and the first-turn
attention banner. The per-run host menu (caret) is S6 and is not built here.

## 1. Critique of what is there (before S5)

| Surface | Finding | Principle | Fix in S5 |
| --- | --- | --- | --- |
| Run item (`NormalRunAction.tsx`) | Says "Run" and nothing about where the agent will run. Once the stored default can be Chat, the same click can open a terminal or a T3 thread. | Visibility, mental model | Display-only host chip beside the label: 'Terminal' or 'Chat'. While the default or chat status loads it reads '…' with aria-label 'Loading default host'. Rust still decides; the chip only reports the default. |
| Run item error toast | Shows `Agent run could not be started: <message>` with no way forward. For a chat refusal the obvious next step, running on a terminal, needs the person to find a control that does not exist yet (S6). | Error recovery ("what happened + what to do next") | Chat refusals get a 'Run in terminal' action in the toast that re-launches with host terminal. |
| Run item / Run now, live chat incumbent with no host | Replacing a live chat run with no chat host refuses `chat_host_unavailable` (D-32). Copy that says "Chat host is not running" plus "Run in terminal" or Retry would loop: both refuse the same way until the old run is ended. | No dead ends, constraints | Its own copy: "The previous chat agent is still live and no chat host is running to stop it. End it, then try again." The only action is 'End previous chat run' (with a confirm step, as EndChatControl does), which needs no host. No Retry, no Run in terminal. |
| Toasts (`ToastHost.tsx`) | Text only, dismiss only. Errors vanish after 8 s. An action in a toast that disappears while a person reads it fails "timed interactions can be extended". | Timed interactions, feedback | Optional actions. A toast with actions stays until it is acted on or dismissed. Buttons have visible focus rings and their own labels; an action that ends a run asks to confirm in place. |
| Run now (`runNow.ts`) | A refusal before the move and a late failure after it read alike ("could not be started … It is now X"), even though the item has moved in the second case. Neither offers a way forward. | Visibility of system state, recovery | Refused before moving: the error toast with chat actions; 'Run in terminal' re-sends Run now with host terminal (the Story is still in Ideas). Moved but not started: warning wording 'Moved to <state>, but the agent did not start: <message>', and 'Run in terminal' launches the converted item as a plain Run item on the terminal (Run now cannot be re-sent: the Story has left Ideas). |
| Launch-failure chicklet (`AutomationFailureChicklet.tsx`) | The title is the raw error string, and a refusal that will never pass on retry shows 'Fix required' with no fix offered. | Error messages, affordance | Chat codes title from `launchFailure.ts`. `chat_host_unavailable`: Retry and Run in terminal. Provider or profile refusal: Run in terminal in place of 'Fix required'. `previous_run_unconfirmed`: Retry, with the chat wording. Live incumbent with no host: 'End previous chat run' only. |
| `previous_agent_not_ended` copy | "Close its terminal session" is wrong for a chat incumbent. | Consistency of words with behaviour | Chat incumbents now settle `previous_run_unconfirmed` (S3); that code gets chat copy. The terminal copy stays for terminal incumbents. |
| Settings default host | The label speaks only of Conversations, though the setting now also routes ticket runs. | Words match behaviour | Label 'New agents start in'; helper 'Applies to Conversations and ticket runs.' |
| Ticket workspace tabs | A ticket's chat-hosted run has no terminal session, so the ticket shows no tab for it: the run would be invisible from the ticket. | Visibility | A Chat tab for each chat-hosted run of the ticket, with no terminal tab. |
| First turn that never reached Ticketry | Nothing tells the person the agent cannot move the ticket. | Visibility, recovery | Warning banner (icon and text) 'Agent has not reached Ticketry. It cannot move this ticket.' with End, role=status. |

## 2. State table

Every error row uses an icon and text as well as colour (the toast icon or the
chicklet's '!').

| Surface | State | What the person sees | Trigger | Leaves when |
| --- | --- | --- | --- | --- |
| Run item (desktop) | Default, host known | 'Run' with a chip 'Terminal' or 'Chat' | Default host and chat status loaded | Press |
| Run item (desktop) | Chip loading | Chip reads '…', aria-label 'Loading default host'; the button stays enabled (Rust resolves) | Default host or chat status loading | Both loaded |
| Run item (desktop) | Chip failed | No chip; button enabled | Default host read failed | Refetch succeeds |
| Run item (desktop) | No chat host installed | No chip: a plain 'Run' (with no chat host every run is Terminal, so the chip would say nothing) | Chat host status Off, or a build without chat | Host installed |
| Run item (browser) | Terminal only | Chip 'Terminal' | Browser development (no chat host, ever) | — |
| Run item | Hover / focus / pressed | Existing hover fill and focus ring; chip unchanged | Pointer, keyboard | Leaves |
| Run item | Loading | aria-busy, disabled, wait cursor (existing) | Launch started | Started or refused |
| Run item | Success | Toast 'Agent run started.'; the run's tab opens | Launch returned | — |
| Run item / Run now | Error: host down | Error toast: '… could not be started: Chat host is not running.' with 'Retry' and 'Run in terminal' | `chat_host_unavailable`, no live chat incumbent on the ticket | Action or dismiss (stays until then) |
| Run item / Run now | Error: provider | Error toast: '… Chat runs only Claude and Codex agents; this stage uses another provider.' with 'Run in terminal' | `chat_provider_unsupported` | Action or dismiss |
| Run item / Run now | Error: profile | Error toast: '… This stage uses a Codex profile, which Chat cannot run.' with 'Run in terminal' | `chat_profile_unsupported` | Action or dismiss |
| Run item / Run now | Error: previous chat unconfirmed | Error toast: "… The previous agent's chat has not confirmed it stopped. Try again shortly." with 'Retry' | `previous_run_unconfirmed` | Retry or dismiss |
| Run item / Run now | Error: live chat incumbent, no host | Error toast: '… The previous chat agent is still live and no chat host is running to stop it. End it, then try again.' with 'End previous chat run' only | `chat_host_unavailable` whose detail says 'live, no chat host installed', or (bare code) a live task-scoped chat run on the ticket in the status holding | Action or dismiss |
| Toast action 'End previous chat run' | Confirming | The button turns into 'End chat' (danger) and 'Keep'; 'End chat' takes focus | First press | 'End chat', 'Keep' or Escape |
| Toast action 'End previous chat run' | Ending / ended / failed | Toast closes; success toast 'Previous chat run ended. You can run the item now.' or error toast with the reason | 'End chat' pressed | — |
| Toast action 'Run in terminal' | Pressed | Toast closes; the launch starts with host terminal; its own success or error toast follows | Press | — |
| Run now | Loading | 'Running now…', aria-busy (existing) | Started | Done or refused |
| Run now | Refused before moving | The error rows above; 'Run in terminal' re-sends Run now with host terminal; the Story stays in Ideas | Preflight refusal (no committed state) | Action or dismiss |
| Run now | Moved, agent not started | Warning toast (amber, warning icon, role=alert): 'Moved to <state>, but the agent did not start: <message>' with 'Run in terminal' (plain Run item on the terminal), or 'End previous chat run' for the incumbent case | Committed state with a chat code | Action or dismiss |
| Launch-failure chicklet | Chat host down | '!n' with title 'Chat host is not running.'; 'Retry' and 'Run in terminal' | Attempt failed `chat_host_unavailable`, no live incumbent | Retry, or Run in terminal accepted: the attempt is then dismissed (`dismiss_automation_attempt`) and the chicklet leaves, so no later Retry can replace the terminal agent. A refused terminal launch keeps the chicklet. (S6, review p3s5 #2) |
| Launch-failure chicklet | Unsupported binding | Title with the provider or profile copy; 'Run in terminal' in place of 'Fix required' | `chat_provider_unsupported` or `chat_profile_unsupported` | Run in terminal accepted (attempt dismissed, as above) |
| Launch-failure chicklet | Folder not a checkout | Title 'Chat runs need a git checkout for this ticket.'; 'Run in terminal' only, never Retry | `chat_folder_not_a_checkout` (S6, review p3s5 #0) | Run in terminal accepted (attempt dismissed) |
| Launch-failure chicklet | Mixed lineages | Retry retries only attempts whose own refusal allows it; a non-retryable chat code is never retried with the others. Non-chat codes title from `launchFailure.ts` when known (e.g. `module_folder_unusable`), else the attempt's error | Several failed attempts on the item or its subtree | Per row above |
| Launch-failure chicklet | Waiting for confirmation | Title "The previous agent's chat has not confirmed it stopped. Try again shortly."; 'Retry' | `previous_run_unconfirmed` | Retry succeeds |
| Launch-failure chicklet | Live chat incumbent, no host | Title with the incumbent copy; 'End previous chat run' only (confirm in place) | `chat_host_unavailable` whose detail says 'live, no chat host installed' | The run is ended; the next Retry or run passes |
| Settings default host | Saved | 'New agents start in' Terminal / Chat, helper 'Applies to Conversations and ticket runs.' | Loaded | Changed |
| Ticket Chat tab | Live / ended | A 'Chat' tab for each live chat-hosted task run of the ticket; with none live, the latest ended one, with its end badge; no terminal tab and no close button | Run in the status holding with host `t3_thread`, scope task, this ticket | A replacement run starts (the ended tab gives way to the live one) |
| First-turn attention | Not reached | Warning banner (icon and text) 'Agent has not reached Ticketry. It cannot move this ticket.' with 'End' (the hosted-chat End control and its confirm, accessible name 'End chat: this ticket's chat run'); role=status | attention_reason `ticketry_mcp_unreached` on a live chat run of the ticket | A later handshake clears it, or End |

## 3. Decisions taken while building

- The live-incumbent row is told apart from a host-down row on the client.
  An automated attempt carries the detail '<run>: live, no chat host
  installed', which the chicklet reads. Run item (desktop) gets a bare code
  and Run now a generic detail, so those check the status holding for a live
  task-scoped chat run on the ticket. No chat-status check: the holding alone
  decides, so a host that is installed but down still reads as host-down
  when no chat run is live.
- Toasts with actions do not time out. A toast's text stays readable and its
  actions stay reachable until the person acts or dismisses it.
- A new 'warning' toast kind (amber, warning icon, role=alert, 8 s like an
  error when it has no actions) carries Run now's moved-but-not-started case,
  so it does not read as a failed move.
- The ticket Chat tab reads the run-status holding, not the module's
  Conversation rows: a ticket run is not a Conversation.
- The unreached banner reuses the hosted-chat End control, so it reads 'End'
  (confirm 'End chat' / 'Keep'), not 'End run'.

## 4. Review checklist (run after the build)

| Check | Result |
| --- | --- |
| Every state in section 2 is built | Yes. Unit cases: `chatRefusal.test.ts`, `runHostChipModel.test.ts`, `taskChatRuns.test.ts`, `ToastActions.test.tsx`, `AutomationFailureChicklet.test.tsx`, `ChatMcpAttentionAction.test.tsx`, `runNowChatRefusal.test.ts`. Browser: `ticket-chat-runs.spec.ts`. |
| Feedback within 100 ms | Run item keeps its busy state; toast buttons close the toast at once; the chicklet shows 'Starting…' / 'Ending…'. |
| Error = colour + icon + text | Toasts: icon and text per kind; chicklet: '!' and title; banner: warning icon and text. |
| Focus visible, keyboard reachable | Toast buttons and chicklet buttons have focus rings; the confirm button takes focus; Escape and Keep go back. |
| No dead ends | The live-incumbent case offers only 'End previous chat run', which needs no host; host-down offers Retry and Run in terminal; provider/profile offer Run in terminal instead of 'Fix required'. |
| Destructive action confirmed | Ending a chat run asks first in every place (toast, chicklet, banner). |
| Timed content can be extended | Toasts with actions never time out. |
| Words match behaviour, no provider named in refusals (D-31) | Yes; the provider refusal names what Chat runs, not the stage's provider. |
| Screen-reader names | Run item keeps its name; the chip is its description; the loading chip is 'Loading default host'. |

## 5. Deviations from the plan and open points

- Run item with no chat host shows no chip (plan: 'Terminal'), on the
  advisor's review: with no host the chip carries no choice.
- The chicklet shows the refusal copy only in its title tooltip, as it did
  before for every failure; a visible message is not added.
- The unreached banner's End reads 'End', from the shared End control, and
  its confirm copy mentions the chat, not the run.
- The incumbent case on Run item (desktop) and Run now relies on the status
  holding having the live chat run; if it is not there yet, the person sees
  host-down copy with Retry and Run in terminal, which are refused again with
  the same code (the second toast is then correct if the run arrived).
- Found while testing: the status holding's query dropped `host`, so every
  run read back as a terminal run (chat runs would open terminal tabs).
  Fixed in `apolloHolding.ts`. The GraphQL error link did not know the chat
  refusal codes and turned them into 'unknown'; fixed in `errorLink.ts`.
