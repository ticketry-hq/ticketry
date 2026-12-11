# Local chat devices

The product direction is recorded in [the device choice decision](../../../docs/plans/2026-12-09-chat-device-choice-decision.md). This slice covers the built-in chat device and attached T3 Code devices usable from this Mac.

## Current interaction

Settings presents the built-in and attached devices as mutually exclusive modes. Selecting one hides the other device's setup and makes connection management appear to change where existing chats live. The launch menu and Composer expose a single Chat action, so a person cannot route one launch to a different device while retaining their default. The interaction should make availability visible at the device row, distinguish the saved default from a one-time launch choice, and show the exact device when a launch cannot proceed.

## Reuse before implementation

- Extend the [existing Conversations settings block](../../../studio/src/features/agent-chat/server-mode/ChatServerBlock.tsx), its connection form and confirmation, and the [runtime contract](../../../studio/src/runtime/contract.ts). Continue storing server snapshots in Apollo and use the device-change event to reread the authoritative native snapshot.
- Extend the [split launch menu](../../../studio/src/features/agents/run-host/RunHostMenu.tsx) and [Composer host choice](../../../studio/src/features/conversations/composer/ComposerHostSelect.tsx). Reuse the menu and segmented control keyboard behavior. Keep terminal and chat as the existing launch kinds.
- Implement per-device status and actions, a Mac-local saved default device kind, and an optional exact environment ID for a one-time chat choice. Carry that ID through existing launch inputs. Use the logical kind for built-in and keep the exact attached environment identity in the Mac-local preference when more than one sign-in can exist. A reconnect to that environment retains the preference.

## State table

| Surface and state | Visible behavior | Action and result |
| --- | --- | --- |
| Settings loading | Present connection status loading with stable controls | Enable device actions when the snapshot arrives |
| Built-in missing or unhealthy | Keep the built-in row visible and show its local install or repair path | Install or check built-in without changing attached |
| Attached not connected | Show Connect in the attached row | Open the existing connection form and focus its input |
| Attached ready | Show connected and any available device details | Check or request Disconnect for this environment |
| Attached expired or offline | Keep the row and saved default visible. Show the precise status | Reconnect when expired, or check when offline. Other ready device remains usable |
| Device action pending | Indicate progress at the initiating device | Disable repeated submission and preserve other rows |
| Disconnect blocked | Show the existing live-chat or cleanup refusal in the initiating row | Keep the connection intact |
| Default saved | Indicate the selected device immediately on a successful response | Keep explicit launch choices available |
| Save or connection fails | Keep the last confirmed snapshot and display native refusal | Retry from the same row with form input preserved until dismissed |
| Launch with one ready device | Keep the familiar generic Chat action when it resolves to that device | Launch on that device |
| Launch with multiple ready devices | Show a named action for each device and identify the default | Dispatch the selected environment ID |
| Default unavailable | Identify the unavailable default and expose any other ready device as an explicit choice | Refuse the default launch or accept the explicitly selected environment |
| Device changes during launch | Show the selected device's refusal and keep Composer content | Retry or choose an available device explicitly |

## Runtime contract

Extend the existing `agent_chat_server_read` result with `environments`, `defaultChatDevice` and `defaultEnvironmentId`. Environment rows contain kind, optional application environment ID, existing status and optional redacted connection details. The kinds are `builtIn` and `attached`. On `chat-devices-changed`, reread the state. Keep `agent_chat_server_connect` and scope `agent_chat_server_disconnect` and `agent_chat_server_set_mode` to the supplied environment when applicable. `agent_chat_server_check` takes an optional environment ID and targets built-in when omitted. Optional explicit `chatEnvironmentId` travels through the existing launch commands.

Keep credentials native and the device preference Mac-local. An existing run continues to use its recorded environment. The phone address uses built-in when available and otherwise follows the attached device.

Retrying the same person-initiated request keeps its exact device choice. An automation retry that starts a new run resolves the current default through the workflow policy. Retrying a handoff to an existing chat continues that chat on its owning environment.

## Review and verification

Exercise both connected, one connected, expired, offline, pending, blocked disconnect, and retry at Settings. Test default and explicit launch from the split menus and Composer, including stale selections, one-device copy, and retained Composer input after refusal. Verify keyboard navigation, focus restoration after cancel and launch failure, accessible device and default labels, and local progress and error announcements. Update the mapped Conversations settings and launch surfaces, their browser suites, and the numbered acceptance gate. The separate live two-Mac proof still covers actual device authentication and session behavior.

The implemented keyboard paths retain focus on the menu caret after launch or cancel. A device disappearance closes a menu whose focused item vanished. Settings returns focus to the device status after a successful in-place action and to the section heading after the first connection replaces the empty row. Composer retains the selected device while a start is pending and keeps the draft and selected device on refusal. The browser cases confirm the desktop-only boundary. Overhaul 949 exercises the device controls with a native runtime fixture and inspects the Composer mutation input.
