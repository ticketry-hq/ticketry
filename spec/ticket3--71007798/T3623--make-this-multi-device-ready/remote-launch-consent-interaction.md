# Accept launches from other machines

The current Board sharing confirmation asks whose Mac this is and explains
board replacement. A person could reasonably interpret turning on sharing
as allowing others to start agents. A separate off-by-default choice names
the effect and appears both on confirmation and in Board sharing settings.

| State | Setting and copy | Action |
| --- | --- | --- |
| Default | Switch is off. Other machines can’t start new runs on this Mac | The person can enable it here |
| On | Switch is on. People on this board can send new runs here | The person can turn it off at any time |
| Saving | Switch keeps its label and shows saving feedback | Wait for the local preference to commit |
| Save failed | Last committed position and plain retry message | Retry the switch on this Mac |
| Turning sharing on or joining | Optional choice after Person selection | Submit commits the choice with sharing. Cancel preserves the old value |
| Peer unavailable | Last observed peer capability is stale | Send to excludes the peer until the link confirms it is reachable |
| Peer opted out | This Mac isn't a launch destination | Existing chat actions still follow the normal chat rules |

Store the preference through the existing host-scoped
[App Settings](../../../studio/src-tauri/crates/config/ticketry-settings/src/app_settings.rs).
A verified link reports the local boolean with peer reachability. Its latest
observation is local status, so there is no replicated setting an off-device
write could change. The destination admission check reads its own preference
at request time. It returns a structured refusal for a new remote launch.
Continuing and ending a chat use their existing commands.

Use the existing [Settings panel](../../../studio/src/features/board-sharing/BoardSharingPanel.tsx)
and confirmation form. Verify keyboard selection, default off, cancel,
retained value after a failed save, propagation to a connected peer, and
discovery refusing to offer a stale or opted-out destination. Confirm through
the two-Mac checklist after the production transport is available.

## Interaction review

The switch is a keyboard-accessible control with a stable label and a
description that states its local effect. Saving and failed saves preserve
the last committed state. The two confirmation forms stage their choice
until submission, so Cancel has no effect on the setting. No board data
contains the local preference. A peer’s last advertised value is paired
with its reachability and cannot make an offline Mac a launch destination.
