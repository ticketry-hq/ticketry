# Adopt a local T3 Code worktree

The Details toolbar already distinguishes an available checkout from an owned or shared one. Its creation button cuts a new checkout, and its discard confirmation assumes Ticketry owns the files. Adoption needs a separate entry and a verified preview. An adopted checkout needs a separate removal action that explains what unlinking does.

Reuse the [worktree toolbar](../../src/features/agents/worktrees/WorktreeBlock.tsx), the [modal host and focus trap](../../src/app/modal/ModalHost.tsx), and the [desktop runtime capability pattern](../../src/runtime/desktopChatMove.ts). Generate the status field from the existing [WorktreeStatus operation](../../src/features/agents/worktrees/operations/worktreeStatus.graphql) after Rust exports it. Implement the chat check, explicit adoption with the checked path, branch and HEAD, and owner-only unlink. Both writes use the worktree toolbar's existing Apollo status key.

| State | Controls and feedback |
| --- | --- |
| Eligible ticket | A chat-enabled desktop shows **Adopt from T3 Code…** alongside **+ Worktree** when status is `none` and `is_shared` is false. |
| Empty or editing | Focus the labeled chat field. Check becomes available with a link or thread ID. Editing clears a prior check. Cancel and Escape close and return focus. |
| Checking | Announce Checking chat. Keep Cancel available and ignore the response if the dialog closes. |
| Checked | Show the chat title, canonical checkout and verified branch. Enable Adopt and describe the existing checkout link. Focus the preview for review. |
| Adopting or unlinking | Announce one pending operation. Disable duplicate submission and dismissal. |
| Refused check or write | Keep the entry, display the reason and offer Retry. Adoption can check again if the checkout changed. Retrying the same confirmed write reuses its operation ID. |
| Linked | Show **Linked from T3 Code** and the branch. Run the existing provider trust check for the adopted path. A declined consent keeps the link and offers Retry trust. Shared descendants see provenance. The owning ticket can open **Unlink worktree** in any desktop build with the runtime capability. |
| Unlink confirmation | Focus Cancel. Copy explains that the branch and files stay. A successful unlink returns to the available toolbar. |

## Interaction review

- The labeled field, check result and commit each have a distinct focus target. Escape restores the opener before submission. Success focuses the next toolbar action. The shared modal traps Tab and keeps the native surface behind the dialog.
- Each pending step announces progress once. Inline errors include an icon and the returned reason, keep the chat entry and focus Retry. Adoption keeps its verified values for a retry and supports another check if those values have changed.
- The toolbar and modal reuse Studio focus, hover, disabled and pressed behavior. The modal wraps its actions and long paths on narrow windows. The flow uses no timed decisions or motion.
- The desktop fixture checks keyboard entry, preview, cancellation, confirmation, provenance and unlink in Chromium and narrow WebKit. Mounted acceptance also exercises failure recovery, owner and platform guards, and Apollo status propagation.
