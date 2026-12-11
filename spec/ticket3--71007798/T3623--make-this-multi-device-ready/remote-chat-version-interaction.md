# Remote chat compatibility

The existing version message belongs to Ticketry’s built-in host and asks the
person to install a compatible build. The person viewing a remote chat might
have neither device in front of them. That copy would send them to an action
they cannot take. Loading the page before checking compatibility can expose
a broken composer or a blank view.

| State | Tab content | Action and next state |
| --- | --- | --- |
| Checking the peer | The existing loading indicator | The selected view checks the exact environment before mounting |
| Version unsupported | Plain incompatibility message with the owning Mac named | Open in T3 Code asks the native host to open the verified thread |
| Open declined or fails | Message stays, with a brief failure explanation | The person may retry Open in T3 Code |
| Peer unreachable | Connection state names the owning Mac. The last run badge stays visible | Existing remote reconnect action checks the peer |
| Peer reports a supported version | The same tab loads the thread | The selected view recovers automatically |
| Tab loses selection during a check | Only its ordinary tab badge remains | A late result cannot mount a view or redirect focus |

Reuse the run-selected [ChatTabBody](../../../studio/src/features/agent-chat/ChatTabBody.tsx)
and its verified view state. The native side owns the destination address,
exact thread and compatibility decision. Studio receives a state and invokes
the action for that run. The content has no address or credentials to guess.
Keep ordinary built-in and attached-host compatibility states in their
existing paths.

Exercise the mismatch before any view is mounted, the keyboard-reachable
action, and a supported-version event that updates the already selected tab.
A browser fixture can supply the scoped view states. A real remote mount and
system-open action require the verified two-Mac connection.

## Interaction review

The tab displays a textual mismatch state and keeps the ordinary lifecycle
badge. The external-open button is keyboard focusable and the native owner
receives a run ID only. A failed open leaves a visible alert and the action
available. A compatible view event recovers the existing selected run.
The browser suite supplies those view events without a remote connection.
