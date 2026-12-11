# Folder setup in Move and Launch

Module folder controls already accept an absolute path or open the local folder picker, and Module Links owns the saved association. Move and Launch need to stop at the same point when the destination lacks a folder. An inline dialog keeps the original action pending and explains why Git is needed.

| State | Feedback and next action |
| --- | --- |
| Folder required | Offer to clone the board repository or choose a checkout. Name the repository and the Mac supplying it. |
| Supplying Mac not named on the roster | Show the repository and say another Mac on this board uses it. The name appears once the Board Mac roster answers. |
| Selecting a folder | Open the local picker. Cancelling the picker returns to the same choices. |
| Cloning | Identify the work in progress and disable duplicate submissions. |
| Checking a folder | Verify the checkout’s remote against the board record. |
| Wrong repository | Explain the mismatch. Choose a different folder or clone. |
| Clone refused or failed | Keep the folder choice visible and give a retry path. |
| Saving the Module folder | Link through the existing local Module Links operation. |
| Ready | Resume the original Move or Launch once with its original inputs. |
| Cancelled | Close the chooser and leave the operation unstarted. |

[ModuleFolderSelection](../../src/features/agents/terminal/ModuleFolderSelection.tsx) supplies the existing picker and [Module Links](../../src/features/module-links/index.ts) saves the folder. The generated Board Module folder presence contract lists repository addresses. [GitPort](../../src-tauri/crates/execution/ticketry-workspace-runtime/src/worktree/status/git.rs) owns Git invocation. The new behaviors are validating the chosen checkout or cloning a board-recorded remote, then continuing the operation.

## Move interaction

| State | Feedback and next action |
| --- | --- |
| Verified remote chat can move here | Show Move here on that selected chat. |
| Verified local chat can be sent | Show Send to with the receiving Mac’s name. |
| Unavailable | State the reason supplied by the runtime. A peer without a folder or consent provides no send destination. |
| Moving | Show progress on that chat and disable repeated requests. |
| Worktree conflict | Explain that Move kept both worktrees and the original chat. Offer a local chat whose prompt names both Macs. |
| Refused | Explain the confirmed reason and where the chat remains. If code reached the destination, name that Mac and reuse the same operation on retry. |
| Outcome pending | Keep the same operation ID and offer Retry Move. Hold other destinations until the outcome is known. |
| Complete | Confirm Move. The status feed supplies the destination’s chat independently. |

The browser fixture supplies the chat run and Move outcomes at the runtime boundary and uses the real Module Links write. The Rust test clones a disposable bare repository. The two-Mac checklist covers the installed Move through the verified worktree and linked fresh-chat flow.

## Review

- Keyboard and pointer actions use the same chooser, with the existing modal focus trap and close path. Cancelling a choice preserves the ticket and leaves its action unstarted. Run item's shortcut and, since 2026-12-11, Run now's R shortcut call the visible action's own launch, so both reach the chooser. Run subtree does not offer it.
- Clone, validation, and saving show separate progress messages. Invalid folders keep the chooser open so the person can change the path.
- The reviewed repository address and folder are sent to the local main WebView’s `desktop_prepare_board_module_folder` command. A changed or departed source requires a new choice. The Move runtime receives the run and destination identities only.
- The chooser names the supplying Mac from the generated Board Mac roster (`LoadBoardSharingMacs`): “<Mac> uses this repository.” With several recorded repositories, each option carries its Mac’s name. Re-checked 2026-12-11 against the review checklist: the Folder required row now holds as written; the added roster-fallback row keeps the dialog usable before the name is known.
- The browser cases cover a local Launch through an actual Module Link write and disposable provider. The Move case checks that the original chat remains when both worktrees changed and that the proposed prompt names both Macs.

### Move completion

| State | Presented behavior |
| --- | --- |
| Reply pending or lost | Keep the source and show Retry Move with the existing operation. |
| Move settled, destination status pending | Show the settled outcome on the source while waiting for the matching destination run on the intended Mac. |
| Destination status matches | Show the fresh destination chat in its own tab. Its first message links to the original, which remains readable. Follow the new tab if the person is still on the source. Keep their current selection if they switched tabs. |
| Provider compatibility unavailable | Desktop offers no Move action until Ticketry can verify destination setup before the first turn. |
