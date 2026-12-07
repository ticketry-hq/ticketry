# Agent chat

A development-gated chat tab beside a run's terminal tab shows that run's T3 chat page as a native child web view on desktop, or links to it in browser development.

Surfaces: browser, desktop
Editions: pocock, core

## Sub-features

- agent-chat-tab: offer a **Chat** tab directly after the terminal tab of each run whose chat host has a thread, while the development gate is open.
- agent-chat-body: show the chat (desktop native view) or a link to it (browser), with a skeleton, state text and recovery buttons for every non-live state.
- agent-chat-close: close the chat tab (tab close button, Command-W from the page or from inside the chat) without touching the run or its terminal.
- agent-chat-keyboard: Command-Left/Right and Command-W reach the workspace from inside a desktop chat view through the native chord bridge.

## How to get to it

The gate opens only in a non-production build, or a production build made with `TICKETRY_AGENT_CHAT=1` (`VITE_TICKETRY_AGENT_CHAT=1`), and only when the page URL has `?agent-chat=1` (`studio/src/features/agent-chat/chatTabGate.ts`). Desktop also needs the chat host compiled in: build with `TICKETRY_AGENT_CHAT=1` (for example `TICKETRY_AGENT_CHAT=1 bun run desktop:dev`), which adds the `agent-chat-dev` Cargo feature (`studio/scripts/agent-chat-build-policy.mjs`). Without it the desktop registers stubs (`studio/src-tauri/crates/app/ticketry-desktop/src/agent_chat/unavailable.rs`), `agent_chat_endpoint` answers null and no chat tab appears even with the gate open. The desktop main window loads without the query and nothing adds it, so on desktop set it by hand, for example by running `location.search = "?agent-chat=1"` from the development build's Web Inspector. With the gate open, the page reads the chat endpoint once: desktop `agent_chat_endpoint`, browser `GET /agent-chat-dev` (`studio/src/runtime/desktopAgentChat.ts`, `studio/src/runtime/browserAgentChat.ts`). Select a Conversation (or any workspace showing a run's terminal tab) whose run appears in the endpoint's `threads`; a tab named **Chat for <terminal label>** follows the terminal tab. Click it, or move to it with Command-Right from the terminal tab. Sources: `studio/src/features/agent-chat/useChatTabs.ts`, `studio/src/features/task-workspace/internal/resolveActiveWorkspaceTab.ts` and `studio/src/features/task-workspace/internal/WorkspaceTabStrip.tsx`.

## Prerequisites

- A running T3 chat host and an endpoint file describing it (format in `studio/src-tauri/crates/execution/ticketry-chat-host/src/dev_endpoint.rs`), named by `TICKETRY_AGENT_CHAT_DEV=<path to the endpoint JSON file>`.
- Desktop: a build made with `TICKETRY_AGENT_CHAT=1` (the `agent-chat-dev` Cargo feature), launched with `TICKETRY_AGENT_CHAT_DEV` set, on macOS 14 or later. The desktop reads the file once at launch (`studio/src-tauri/crates/app/ticketry-desktop/src/agent_chat/state.rs`); when the variable is unset, the file is invalid, or macOS is older than 14 (chat views need their own data store), the endpoint is null and no chat tab is offered.
- Browser development: the GraphQL adapter reads `TICKETRY_AGENT_CHAT_DEV` once at startup and serves its public view (origin, environment id, run-to-thread map; never the token) at `/agent-chat-dev`, answering 404 when unset.
- A run with a thread in that map. Runs without one get no chat tab.
- Desktop for the native view, state events and chat-view chords; browser development shows only the link.

## Expected behavior

- **Tab:** the chat tab sits directly after its run's terminal tab, uses the same lifecycle badge as the terminal tab plus a chat glyph, and is not draggable. It is presentation-only: it is never written to the saved tab order or restored by itself; selecting it remembers the run's terminal as the durable workspace target (`durableWorkspaceTarget` in `studio/src/features/workspace-state/studioWorkspaceTarget.ts`), so a reload lands on the terminal tab. The run's terminal session stays the selected terminal (mounted, hidden) while the chat tab is shown, so the Conversations row stays selected (`studio/src/app/shell/ticket-workspace/tasks/internal/instantRunTicketNavigation.ts`).
- **Body states (desktop):** each selection takes a new page-owned selection number; the body draws the skeleton at once, subscribes to `agent-chat-state` before `agent_chat_select`, and ignores events from older selections. Loading and returning show the skeleton; signing-in adds **Signing in to the chat host…** after one second; live draws nothing (the native page is on top) and moves the keyboard into the chat once per selection. The host reports live only once it has shown the view: a reselected chat reports loading until its new frame is placed and a sample shows it, so the body shows the skeleton rather than a blank area, and a focus request that reaches a view not shown yet (or hidden by an overlay) is kept until the host shows it (`studio/src-tauri/crates/app/ticketry-desktop/src/agent_chat/views/show_steps.rs`); wandered shows **This chat left its thread.** with **Back to this chat**; host-unreachable shows **Chat host is not responding. The agent may still be running.** with **Retry**; sign-in-failed shows **Could not sign in to the chat host.** with **Retry**; thread-archived and thread-missing name the ending without a retry; a refused select shows **Could not open this chat: <reason>** with **Retry**. Retry and Back close the view and select afresh. State text has `role="status"`; errors carry an icon and text; the skeleton pulses only without reduced motion. Source: `studio/src/features/agent-chat/chatTabStates.ts`, `studio/src/features/agent-chat/ChatTabBody.tsx`.
- **Placement:** the body's rectangle is sent with `agent_chat_place` (logical CSS px, coalesced per animation frame, the same clipped frame the native terminal uses). The view is deselected when the tab is left, the workspace is covered by another workspace, Module Manager or a state or conversation configuration overlay opens (each makes the workspace inactive), the page is hidden, or the body unmounts; a select that would land after its own deselect is never sent. Source: `studio/src/features/agent-chat/useChatViewPlacement.ts`.
- **Overlays:** one window-level owner sends `agent_chat_set_overlay` on transitions only: true while the modal stack or a dialog is open, or a menu, listbox, tooltip or native-terminal overlay overlaps the chat body; the body then shows the Covered skeleton. Updates are sent one at a time, each after the host applied the one before it. Module Manager and the configuration overlays deselect the chat instead (see Placement), so they send no overlay update. Leaving the chat while an overlay is open reports it closed. Source: `studio/src/features/agent-chat/useChatOverlayOcclusion.ts`.
- **Browser:** the body shows **Chat opens in the browser** with **Open this chat** linking to `<origin>/<environment>/<thread>` in a new tab (`rel="noopener noreferrer"`).
- **Close:** the close button, page Command-W (or the `q` alias) while the chat tab is selected, and Command-W from inside the chat view call one function: it hides the chat tab for the rest of the page and closes the native view; when that chat was the selected tab, the run's terminal becomes selected with the keyboard in it, and closing a chat tab that is not selected leaves the selection where it is. The run keeps running. A reload offers the chat tab again. Sources: `studio/src/features/agent-chat/closeChatTab.ts`, `studio/src/app/navigation/chatNavigation.ts`.
- **Chords from a chat view:** the desktop host reports Studio chords pressed inside a chat on `native-terminal-chord` with an `agent-chat-` handle. Close-tab, Command-Left/Right, body-disengage and Module Manager act only when that chat is the selected chat and no modal is open; panel toggle, Settings and module positions act as from the terminal. Terminal chord routing is unchanged. Source: `studio/src/app/navigation/nativeChatChords.ts`.
- **Unavailable:** with the gate closed, no thread for the run, a 404 or a failed endpoint read, no chat tab is offered and the terminal is unchanged.

## Verifying it

Run `bun run --cwd studio test -- src/features/agent-chat src/app/navigation/nativeChatChords.test.ts src/features/task-workspace/internal/resolveActiveWorkspaceTab.test.ts src/features/task-workspace/internal/chatTabDropMarker.test.ts src/features/agents/actions/selectedAgentRun.test.ts src/runtime/agentChatEndpoint.test.ts` for the state table, selection ordering, placement, overlay transitions and their order, closing, chord routing, tab resolution, drop markers and the selected run with a fake runtime. `studio/src/test/overhaulAgentChatOcclusionAcceptance.test.tsx` (`overhaul-922`) covers modal occlusion through the real modal store. Observe `agent-chat-body` (`data-run-id`), `agent-chat-skeleton`, `agent-chat-state` (`data-state`) and the **Chat for …** tab. `cargo test -p ticketry-desktop --features agent-chat-dev agent_chat` (from `studio/src-tauri`) covers the host's view registry: selection counters, reselect, show and Live reporting, focus requests and the route guard's decisions. Native view placement, switching, overlays, focus and chords are checked on desktop by `bun run --cwd studio test:e2e:desktop:agent-chat` (`studio/scripts/desktop-agent-chat-acceptance.mjs`): it builds the acceptance app with `TICKETRY_AGENT_CHAT=1`, and the in-app driver (`studio/src-tauri/crates/app/ticketry-desktop/src/agent_chat/acceptance_driver.rs`) drives two chats and writes a report the script checks. It needs a running T3 sidecar and a `TICKETRY_AGENT_CHAT_DEV` file naming at least two runs, and skips with a reason otherwise.

## End-to-end suite

Suite: studio/e2e/features/agent-chat.spec.ts

| Sub-feature | Success | Cancel | Error | Empty | Entry points | Persistence |
| --- | --- | --- | --- | --- | --- | --- |
| agent-chat-tab | @case-agent-chat-browser-link | n/a: offering a tab has no cancel step | @case-agent-chat-endpoint-error | @case-agent-chat-unavailable | @case-agent-chat-browser-link | @case-agent-chat-browser-link |
| agent-chat-body | @case-agent-chat-browser-link | n/a: the body has no cancel step | desktop-only: host state events come from the native chat view | desktop-only: the skeleton and states need the native chat view | @case-agent-chat-browser-link | n/a: chat view state is page-local and never persisted |
| agent-chat-close | @case-agent-chat-close | n/a: closing has no confirmation | n/a: closing a tab cannot fail in the page | @case-agent-chat-unavailable | @case-agent-chat-close | @case-agent-chat-close |
| agent-chat-keyboard | @case-agent-chat-browser-link | n/a: tab navigation has no cancel step | desktop-only: chords from inside a chat view need the native key monitor | n/a: navigation needs at least the terminal tab | @case-agent-chat-close | n/a: navigation keeps no state |

The adapter reads `TICKETRY_AGENT_CHAT_DEV` once at startup, before the suite's runs exist, so the suite answers `/agent-chat-dev` itself (`page.route`) with the launched run's id; launch, tabs and the terminal are the real stack. The e2e stack serves a development build, so only `?agent-chat=1` is needed.

## Relevant code

- `studio/src/features/agent-chat`: gate, endpoint, state table, view-state store, placement, overlay owner, tab body, chat tab and close.
- `studio/src/runtime/desktopAgentChat.ts`, `studio/src/runtime/browserAgentChat.ts`, `studio/src/runtime/agentChatEndpoint.ts` and `studio/src/runtime/contract.ts`: the `agentChat` runtime contract.
- `studio/src/features/task-workspace/internal/resolveActiveWorkspaceTab.ts`, `studio/src/features/task-workspace/internal/selectChatTab.ts`, `studio/src/features/task-workspace/internal/WorkspaceTabStrip.tsx` and `studio/src/features/task-workspace/internal/WorkspaceTabBody.tsx`: chat tab placement, selection and body.
- `studio/src/app/navigation/nativeChatChords.ts` and `studio/src/app/navigation/chatNavigation.ts`: chords and Command-W.
- `studio/src-tauri/crates/app/ticketry-desktop/src/agent_chat` and `studio/src-tauri/crates/app/ticketry-dev-tools/src/bin/ticketry_graphql_adapter/agent_chat_dev.rs`: desktop host and browser endpoint.

## Gotchas

- Closing a chat tab is page-local: the dismissal is never persisted, so a reload offers the tab again while the run has a thread.
- The terminal tab and chat tab of one run share the run's lifecycle badge; the badge is the run's, not the chat view's.
- The chat body is mounted only while its tab is selected: another tab unmounts it, and a covered workspace hides its ancestors with the `hidden` attribute (`display: none`), so the body can measure 0x0. Only the run's terminal host underneath is kept with `invisible`. Placement is therefore gated on selection (`workspaceActive`), never on layout.
- The chat tab is not in the saved tab order, so a tab dropped on the far side of a terminal that has a chat tab is saved after the terminal and drawn after the chat tab; that drop's marker is drawn on the chat tab's far edge (`studio/src/features/task-workspace/internal/chatTabDropMarker.ts`).
- Editing `studio/src/features/agent-chat/useChatViewState.ts` in development reloads the page instead of hot-updating it: the host's selection counter resets only on a main-page load.
- The terminal's transition shield (`native-viewer-transition-shield`) lies over the body, not over the chat, and never counts as an overlay.
- Related: [Conversations](conversations.md), [Ticket workspace tabs](ticket-workspace-tabs.md), [Native terminal input and shortcuts](native-terminal-input-and-shortcuts.md).
