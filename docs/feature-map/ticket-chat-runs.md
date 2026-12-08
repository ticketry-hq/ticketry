# Ticket chat runs

A ticket's own runs (Run item, Run now and automated stage launches) start on the host the person chose, or on the stored default host when nobody chose (Phase 3 S5, D-9). A chat-hosted ticket run opens as the ticket's **Chat** tab. When the chat host refuses a run, every surface says why without naming a provider and offers only ways out that can pass (D-10, D-31).

Surfaces: browser, desktop
Editions: pocock, core

## Sub-features

- ticket-chat-run-host-chip: Run item names where the default run goes ('Terminal' or 'Chat') with a display-only chip; Rust still decides.
- ticket-chat-run-refusal: a chat refusal of Run item or Run now shows a toast that stays until it is acted on, with only the ways out that can pass.
- ticket-chat-launch-failure: the launch-failure chicklet of an automated stage launch shows a chat refusal's copy and its ways out.
- ticket-chat-tab: a ticket's chat-hosted run is its **Chat** tab, with no terminal tab behind it.
- ticket-chat-unreached: a live chat run whose first turn never reached Ticketry shows a warning with **End** on the ticket.

## How to get to it

Select a Story and use **Run item** (`Meta+Enter`) or, for a Story in Ideas, **Run now**. The stored default is Settings > Conversations **New agents start in** ([Settings](settings.md)). Neither control sends the default: Run item sends no host and Run now omits `$host`, so Rust resolves it (`resolve_ticket_host`); only **Run in terminal** sends `host: "terminal"` (desktop `desktop_launch_default_coding_agent{issueId, host}`, GraphQL `run_now(..., host)`). Automated launches carry their failures to the chicklet in the ticket's toolbar ([Agent lifecycle and status](agent-lifecycle-and-status.md)).

## Prerequisites

- Chat runs need the supervised chat host (desktop, `TICKETRY_AGENT_CHAT=1` builds or development). Browser development has none: every ticket run there is a terminal run and the chip reads 'Terminal'.
- With no chat host installed (chat host status Off) Rust always resolves Terminal, so the desktop chip is hidden and Run is plain.

## Expected behavior

- **Host chip:** beside **Run** a small chip reads 'Terminal' or 'Chat' from the stored default; it is the button's accessible description (`aria-describedby`), so the name stays **Run item**. While the default is read it shows '…' (aria-label **Loading default host**) and the button stays enabled; a failed read hides it. Browser: always 'Terminal'. Desktop with chat status Off, or a build without chat: hidden. Source: `studio/src/features/agents/run-host/runHostChipModel.ts`, `RunHostChip.tsx`.
- **Refusal toasts:** a chat refusal is an error toast `<lead>: <reason>` with buttons, and a toast with buttons never times out. `chat_host_unavailable`: **Chat host is not running.** with **Retry** and **Run in terminal**. `chat_provider_unsupported`: **Chat runs only Claude and Codex agents; this stage uses another provider.** and `chat_profile_unsupported`: **This stage uses a Codex profile, which Chat cannot run.**, each with **Run in terminal** only. `previous_run_unconfirmed`: **The previous agent's chat has not confirmed it stopped. Try again shortly.** with **Retry**. A live chat run with no chat host to stop it (Rust refuses `chat_host_unavailable`, S3): **The previous chat agent is still live and no chat host is running to stop it. End it, then try again.** with only **End previous chat run**, which first turns into **End chat** (danger, takes focus) and **Keep** (Escape also goes back), then ends the run without a host and says **Previous chat run ended. You can run the item now.** Retry and Run in terminal are not offered there: both would be refused the same way. The page tells this case apart by the refusal's detail (`<run>: live, no chat host installed`) when it has one, else by a live task-scoped chat run on the ticket in the run-status holding. Pressing a button closes the toast. Sources: `studio/src/features/agents/launch-refusal`, `studio/src/app/shell/ToastActions.tsx`, `toastStore.ts`.
- **Run item:** **Retry** sends the same launch again; **Run in terminal** sends it with `host: "terminal"`. Source: `studio/src/app/shell/ticket-workspace/selected-ticket/details/NormalRunAction.tsx`.
- **Run now:** a refusal before the move keeps the Story in Ideas: **Run now could not be started: <reason>**, and its buttons send Run now again (Run in terminal with `host: "terminal"`). A refusal after the move is a warning toast **Moved to <state>, but the agent did not start: <reason>**, whose buttons run the moved item as a plain Run item, because the Story has left Ideas. Sources: `studio/src/features/work-items/runNow.ts`, `runNowChatRefusal.ts`.
- **Chicklet:** a failed automated attempt with a chat code takes its title from the same copy. `chat_host_unavailable` keeps **Retry** and adds **Run in terminal**; a provider or profile refusal shows **Run in terminal** in place of **Fix required**; the live-incumbent case shows only **End previous chat run** (confirm in place, **Ending…** while it runs). Sources: `studio/src/features/agents/lifecycle/AutomationFailureChicklet.tsx`, `ChatRefusalChickletActions.tsx`.
- **Chat tab:** each live chat-hosted task run of the ticket is a **Chat** tab with no terminal tab; with none live, the latest ended one stays, with its end badge. The tab has no close button. Opening a chat-hosted run from status (or after a Run with Chat default) selects that Chat tab, never a terminal tab; after a Run whose default is Chat the page waits up to 5 s for the run to reach the holding before selecting it. Sources: `studio/src/features/agent-chat/taskChatRuns.ts`, `chatTabModel.ts`, `useChatTabs.ts`, `studio/src/features/work-items/taskRunTabActivation.ts`.
- **Not reached:** a live chat run on the ticket with attention reason `ticketry_mcp_unreached` shows a `role="status"` warning under the toolbar: **Agent has not reached Ticketry. It cannot move this ticket.** with **End** (the hosted chat End control, with its confirm). It goes when a later handshake clears the reason or the run ends. Source: `studio/src/features/agents/lifecycle/ChatMcpAttentionAction.tsx`.

## Verifying it

Run `bun run --cwd studio test -- src/features/agents/launch-refusal src/features/agents/run-host src/features/agent-chat/taskChatRuns.test.ts src/features/agents/lifecycle/AutomationFailureChicklet.test.tsx src/features/agents/lifecycle/ChatMcpAttentionAction.test.tsx src/features/work-items/runNowChatRefusal.test.ts src/app/shell/ToastActions.test.tsx` for every refusal's copy and buttons, the incumbent rule, the chip's states, the tab rule, the chicklet and the banner. `cargo test -p ticketry-launch resolve_ticket_host` and `cargo test -p ticketry --test graph_run_service chat_campaign` cover host resolution and a chat campaign.

## End-to-end suite

Suite: studio/e2e/features/ticket-chat-runs.spec.ts

| Sub-feature | Success | Cancel | Error | Empty | Entry points | Persistence |
| --- | --- | --- | --- | --- | --- | --- |
| ticket-chat-run-host-chip | @case-ticket-chat-run-item-host | n/a: the chip is display-only | n/a: a failed default read hides the chip (unit test runHostChipModel.test.ts) | desktop-only: Chat, loading and the hidden no-host chip need the desktop chat host status (unit test runHostChipModel.test.ts) | @case-ticket-chat-run-item-host | n/a: the chip reads the stored default; saving it belongs to settings |
| ticket-chat-run-refusal | @case-ticket-chat-run-item-refusal | @case-ticket-chat-refusal-dismiss | @case-ticket-chat-run-now-refusal | n/a: a refusal always has a reason and at least one way out | @case-ticket-chat-run-item-refusal @case-ticket-chat-run-now-refusal | @case-ticket-chat-run-now-refusal |
| ticket-chat-launch-failure | desktop-only: an automated chat launch needs the supervised chat host (unit test AutomationFailureChicklet.test.tsx) | desktop-only: Keep on End previous chat run (unit test AutomationFailureChicklet.test.tsx) | desktop-only: a chat refusal of an automated launch needs the supervised chat host (unit test AutomationFailureChicklet.test.tsx) | n/a: the chicklet shows only for a failed attempt | desktop-only: the chicklet's chat buttons need a chat refusal from the host | n/a: attempts are server state shown by agent-lifecycle-and-status |
| ticket-chat-tab | desktop-only: a chat-hosted ticket run needs the supervised chat host, and the status stream's snapshot replaces any injected run (unit test taskChatRuns.test.ts) | n/a: the ticket Chat tab has no close step | desktop-only: an ended chat run's tab needs the chat host (unit test taskChatRuns.test.ts) | n/a: a ticket without chat runs shows no Chat tab (unit test taskChatRuns.test.ts) | desktop-only: opening it from a Run or from status needs a chat-hosted run | desktop-only: restoring it needs a chat-hosted run |
| ticket-chat-unreached | desktop-only: the attention reason comes from a chat run's first turn on the chat host (unit test ChatMcpAttentionAction.test.tsx) | n/a: Keep belongs to the End control (agent-chat) | desktop-only: a refused End belongs to the End control (agent-chat) | n/a: no banner without the reason (unit test ChatMcpAttentionAction.test.tsx) | desktop-only: the banner needs a live chat run | n/a: the reason is server state on the run |

The e2e stack runs no chat host, so Rust resolves every ticket run there to the terminal. The refusal cases answer the first `CreateTerminalSession` or `RunWorkTrackerWorkItemNow` themselves with the refusal a chat host would give (`page.route`) and let the way out reach the real stack: `@case-ticket-chat-run-now-refusal` checks that the first Run now sends no `host` and that **Run in terminal** sends `host: "terminal"`, which the real backend accepts and runs. The browser sends no host on Run item (it has no chat host), so **Run in terminal** there re-sends the same terminal launch.

## Relevant code

- `studio/src/features/agents/launch-refusal`: refusal copy, ways out, incumbent detection and the toast.
- `studio/src/features/agents/run-host`: the Run item host chip.
- `studio/src/app/shell/ToastActions.tsx`, `studio/src/app/shell/toastStore.ts`, `studio/src/app/shell/ToastHost.tsx`: toast buttons, confirm in place and the warning kind.
- `studio/src/features/agents/terminal/internal/launchDefaultAgent.ts`, `studio/src/features/work-items/internal/runNowTransport.ts`: the person's host choice.
- `studio/src-tauri/crates/execution/ticketry-launch` (`resolve_ticket_host`) and `studio/src-tauri/crates/app/ticketry-desktop/src/desktop/commands.rs`: host resolution.

## Gotchas

- Never declare `$defaultHost` or send the stored default from the page: an unsupplied declared variable reads as an explicit null on the server.
- The run-status holding query must carry `host`: without it every run read back as a terminal run (fixed in S5, `studio/src/features/agents/status/apolloHolding.ts`).
- A serial Graph Run or a module-checkout child on Chat needs a registered checkout row for the module folder; the product does not create one yet, so such children are refused `module_folder_unusable` (open question, S5).
- Related: [Agent launch](agent-launch.md), [Agent chat](agent-chat.md), [Agent lifecycle and status](agent-lifecycle-and-status.md), [Settings](settings.md).
