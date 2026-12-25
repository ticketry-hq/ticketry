# Phone app

A phone-sized app manages the tickets on one Mac and directs its agents, and the Mac's Settings > Phone turns that on, pairs phones and removes them.

Surfaces: browser, desktop, manual
Editions: pocock, core

## Sub-features

- `phone-app-mac-switch`: On the Mac, turn the phone link on or off in Settings > Phone, with the warning and why phones cannot connect.
- `phone-app-mac-add-phone`: On the Mac, show a code to type on the phone, how long it lasts, the address, and the Tailscale command for a phone elsewhere.
- `phone-app-mac-devices`: On the Mac, list paired phones with when each was last seen, and remove one after a confirm.
- `phone-app-pairing`: On the phone, pair with the code, and return to pairing when the Mac removes the phone.
- `phone-app-home`: List what is running or waiting, then every module, or one module's tickets by state.
- `phone-app-ideas-and-search`: Save a new idea to a module, and find a ticket by title or number.
- `phone-app-ticket-moves`: Read a ticket and move it, with the moves its workflow does not allow shown disabled.
- `phone-app-starts`: Start an agent on a ticket, run its sub-tickets one at a time, build an idea now, and stop an agent.
- `phone-app-agent-chat`: Read an agent's chat as it grows and reply to it.
- `phone-app-answers`: Answer an agent's question or permission request with buttons or text.
- `phone-app-conversations`: List a module's or every module's conversations, chats that belong to no ticket, and open one in the agent's chat.
- `phone-app-conversation-actions`: Start a conversation in a module, and rename, stop or close one.
- `phone-app-connection`: Say when the Mac is offline, and lock changes until it is back.

## How to get to it

**On the Mac.** Open **Studio settings** from the footer **Open Settings** button (or the `settings` keymap action, E by default), then choose **Phone** in the **Settings sections** tablist. **Ticketry on your phone** is the first section; the T3 app's own pairing is below it when the build offers chat ([Phone pairing](phone-pairing.md)). The tab appears when the runtime has a phone link (`phoneLinkOffered()`) or the build offers chat (`chatAvailable()`), so a desktop build without chat still has it. Browser development has no phone link to set up and shows only the T3 section.

**On the phone.** `bun run phone:dev` opens the phone window with its page on `127.0.0.1:5190`; `bun run phone:build` makes `Ticketry Phone.app`; `bun run phone:iphone` builds it for the connected iPhone and installs it. The page is `studio/phone.html`, which every Studio dev server also serves at `/phone.html`. Unpaired, it opens on **Connect your Mac**. Home's **Add or search** button opens **Search tickets**, **New conversation** and **New idea**. A module's **Conversations** section has its own **New conversation**.

## Prerequisites

Beyond the [index baseline](README.md):

- **Mac's setting:** the desktop app. The phone link listens on `127.0.0.1:45210` (`TICKETRY_PHONE_LINK_PORT` moves it) and is off by default.
- **Phone screens in a browser:** `TICKETRY_PHONE_LINK=1 bun run web -- --temp-sqlite` makes the development adapter serve the phone link and prints a code. `TICKETRY_PHONE_LINK_CODE` fixes a code that never expires. The page reaches the link through Vite's `/phone-link` proxy (`TICKETRY_PHONE_LINK_ORIGIN`). The browser suites set all of these per stack, on a port of their own.
- **Reading, replying and answering:** a chat run on the paired Mac's chat host, which browser development never runs. In development `/phone.html?demo=<scenario>` shows the same screens over invented data and needs no Mac.
- **An iPhone:** iOS 16.4 or later. On the Mac, Xcode with an Apple account and its Apple Development certificate, and `xcodegen`. The iOS platform download, which holds the simulator, is not needed. `phone:iphone` offers this Mac's own Tailscale address on the phone; `TICKETRY_PHONE_MAC_ADDRESS` names another. An app signed with a free Apple account stops opening after 7 days and has to be installed again.
- **A phone that is not this Mac:** a path to the loopback port, such as `tailscale serve`. Ticketry shows the command and never runs it.

## Expected behavior

- **Mac: switch.** Off by default. The warning under it says a paired phone can direct agents that run commands on this Mac. A change shows **Saving…**; a refused change puts the switch back and says why. On and listening says **On. Paired phones can connect.** and offers **Add phone**. On without a listener says **On, but phones cannot connect.** with the desktop's sentence (another program on the port, for example) and **Retry**, and offers no code. A problem while it is off (a list of phones that cannot be read) shows under **Off. No phone can connect.** A failed first read has **Retry**.
- **Mac: add a phone.** **Add phone** shows the code large, with **Copy code**, **Expires in m:ss · It works once.**, the address for the phone app on this Mac, and the steps for a phone elsewhere with the exact `tailscale serve` command. Settings reads the status every 2 s while the code is up. A device that was not listed when the code was made closes the card, says **Paired with <name>.** and highlights its row for 3 s. At the end of its time Settings reads once more, then says the code expired and offers **Show a new code**. **Close** hides the code. A code that could not be made says why, and **Add phone** tries again.
- **Mac: paired phones.** Each row shows the name, when it paired and when it was last seen. **Remove <name>** asks in the row with **Keep** focused; a removal says **Phone removed.** and moves focus on; a failure keeps the row with **Retry**. The list stays while the link is off, so a phone can still be removed.
- **Phone: pairing.** **Connect** needs a whole code; typing fills in the dash. **Change address** opens **Address of your Mac**, which starts at this Mac's own, or in an iPhone build at the Mac that built it. A refused code, no answer and a version difference each have their own sentence, and what was typed stays. Pairing says **<Mac> connected**. The pairing survives a reload. When the Mac no longer accepts the phone it returns to pairing with **This phone was removed from <Mac>. Pair again to continue.**
- **Phone: home.** **Now** lists runs across all modules, or the open module, of tickets and conversations alike: waiting for a person first and longest first, then failed, result, starting and working. A failure or result more than a day old folds under **Earlier**, and a run another Mac lost is not listed. **All** lists the visible modules in the Mac's order; a module lists its tickets under their states in workflow order, with finished states folded. Forty tickets show per state until **Show more**. **Conversations** stands between **Now** and the modules or tickets. A ticket with a live run opens the agent; any other opens its details. A module with no folder says **No folder linked. Link one on your Mac to start work here.**
- **Phone: ideas and search.** **New idea** needs a title; its module starts at the one in view. Closing it with words in it says **Draft kept** and the words return, also after a reload. **Save to Ideas** says **Saved to <module>** and opens that module; a failure keeps the sheet with **Try again**. Saving the same words again cannot make a second ticket, also from a sheet closed and opened meanwhile. Search matches titles and numbers in every module; with no match it offers **Save it as a new idea**, or **Finish your kept idea first** while a draft is kept. Back from a result returns to the same hits.
- **Phone: moves.** The ticket shows its description, sub-tickets and parent. Its state button opens **Move <key>**: the current state first (**Now**), then the workflow in order. A state the workflow does not reach is disabled with the reason. A state that starts an agent on arrival says **Starts an agent** before it is chosen. With an agent already on the ticket here, it says **Continues this agent** where the workflow hands the next step to that agent, and **Replaces this agent** where it does not; an agent on another Mac is named with its Mac. A move to a finished state says **Stops this agent**. A move says **Moved to <state>**, **Moved to <state>. <Agent> is stopped**, **Moved. <Agent> takes the next step**, or **Moved. Starting agent** with **Open** while the ticket shows **Starting…**; a refusal stays in the sheet, and shows as a message once the sheet is closed.
- **Phone: starts.** **Start…** never starts on the first tap. The sheet warns about unfinished blockers and offers what applies: the model saved for the ticket, its parents or its state (chosen unless the person picks an agent), Claude or Codex for one ticket, **Run n one at a time** for open sub-tickets, and **Build it now** for a Story in Ideas with no sub-tickets. A start that is not possible says why. The start shows as **Starting…** at once; a failure says so with **Retry**, which cannot start twice. When **Build it now** moved the ticket and then failed, **Retry** starts the agent set for the state it is in now. One ticket and **Build it now** always start a chat run; sub-tickets use what is set for each. **Stop agent…** asks first and says files already changed stay. A chat that failed stays on the board until **Clear failed agent…** in **More actions**, or until another agent is started in its place, which ends it.
- **Phone: agent chat.** The prompt that started the run folds behind **Show starting prompt**. New output scrolls into view only for a reader at the end; others get **New output**. The one button in the box stops the agent until there is text to send. A reply shows at once as **Sending…**; one that failed stays with **Retry** and **Edit**, and is not sent twice. One sent while the agent is busy says **Waits until this step is done**. An unsent reply survives closing the app. A terminal run shows its status and **Stop agent…** only; a run on another Mac says **Runs on <Mac>. Open it there.** and offers neither.
- **Phone: answers.** A question shows its choices as buttons and takes typed text instead; several questions go one at a time with **Previous**. Typed words stay on their question as **Your words**, and the box says **This will answer the question.** while its text would. A failed answer has **Retry** until something is changed; then it is sent like a new one. A permission shows what the agent wants to do, with the decisions that agent accepts. After an answer, **Next: <key>** opens the next agent that waits; a conversation is named by its title. A request the agent no longer waits on says to open it on the Mac.
- **Phone: conversations.** Only T3 chats that belong to a module and to no ticket are listed; terminal conversations, shells and planning runs never are, and closed chats leave the list. A row shows the name, agent and time, on **All** also the module, and the status in words. Live ones come first, then ended ones marked **Ended**, **Lost** or **Failed**, newest first. **All** shows five until **Show more** and leaves the section out when there are none; a module without any says **No conversations here yet.** The heading says how many are live and folds the section, in every module and after a restart. A chat used elsewhere says **Active outside Ticketry** until it is opened; a mark the Mac does not clear is tried again at the next opening. One without a name is an **Untitled conversation**; an open Codex chat takes the name of its thread, but never over a name a person gave. One in a module the Mac hides shows only in **Now**. A conversation opens in the agent's chat, with the person's first message in the open. An ended one can still be read and offers **New conversation…** in its module.
- **Phone: starting and managing a conversation.** **New conversation** takes a first message, a module (the one in view is chosen) and **Default**, **Claude** or **Codex**, limited to the agents turned on. **Start** waits for a message; a module without a folder says why nothing can start there. It says **Starting…**, then opens the chat; closed meanwhile, it says **Conversation started** with **Open**. A failure keeps the message with **Try again**. The draft and its request survive closing the sheet and the app, so the same words, module and agent can never start a second agent; changing any of them asks anew. **More actions** offers **Rename…** and **Stop agent…** while it is live, and **Close chat…** always. Closing asks first, says that it stops a live agent and that the chat leaves the list on the Mac too, and returns to the list. A new name shows on both devices, whichever gave it.
- **Phone: connection.** Nothing shows while the Mac answers. After 3 s without it a banner reads **Mac offline. Read only, from <time>**, changes are disabled and the last known board stays. It reconnects by itself, also while the window is covered. A version difference says to update Ticketry on the Mac first.

## Verifying it

| Existing coverage | What it establishes | Narrow command |
| --- | --- | --- |
| `studio/src/features/phone-link` (its `*.test.tsx` file) | Every state of the Mac's section over a fake desktop runtime: off, on, a code and its last second, paired, remove, a taken port, unreadable settings. | `bun run --cwd studio test src/features/phone-link` |
| `studio/src/runtime/desktopPhoneLink.test.ts` | The four desktop commands, their arguments, parsing and refusals. | `bun run --cwd studio test src/runtime/desktopPhoneLink.test.ts` |
| `studio/src/test/overhaulPhoneAppSettingsAcceptance.test.tsx` | overhaul-1002 turn on, pair and remove from the footer through Settings; 1003 the section without a chat build, and none in the browser. | `bun run --cwd studio test src/test/overhaulPhoneAppSettingsAcceptance.test.tsx` |
| `studio/src/phone` (its `*.test.ts` and `*.test.tsx` files) | The phone page's own logic and screens over fake data: also which runs are conversations, when their list is read again, and request ids across a retry, a reload and changed words. | `bun run --cwd studio test src/phone` |
| `studio/src-tauri/crates/surfaces/ticketry-phone-link` | Pairing, removal, streams, GraphQL, once-only starts and run routes, of tickets and conversations, over a real loopback listener. | `cargo test --manifest-path studio/src-tauri/Cargo.toml -p ticketry-phone-link` |
| `studio/src-tauri/crates/app/ticketry-phone` | The phone app's Rust side against a fake Mac: the sign-in it stores, calls and streams. | `cargo test --manifest-path studio/src-tauri/Cargo.toml -p ticketry-phone` |
| `studio/scripts/phone-dev.test.mjs` and `studio/scripts/phone-iphone.test.mjs` | The phone launcher's window, page server and cleanup; what the iPhone build runs, signs and installs on. | `bun run --cwd studio phone:test` |

Manual check: in a development desktop build turn the switch on, pair the window `bun run phone:dev` opens, start a chat run from it, answer a question, start, rename and close a conversation, then remove the phone and see the window return to pairing. No automated test joins the desktop app, the phone window and a real chat host.

## End-to-end suite

Suite: studio/e2e/features/phone-app.spec.ts

The board cases use the real path in a 390 by 844 window: the page, the proxy, the development adapter's phone link and its GraphQL. The agent cases use the page's invented data. The conversation lists use the Mac's real answer with ended chat rows added, because no chat host runs there (`studio/e2e/phone-conversation-support.ts`). Settings on the Mac is a desktop surface.

| Sub-feature | Success | Cancel | Error | Empty | Entry points | Persistence |
| --- | --- | --- | --- | --- | --- | --- |
| `phone-app-mac-switch` | desktop-only: the setting needs the desktop's phone link commands | n/a: the switch has no confirm to cancel | desktop-only: a taken port is a desktop state | desktop-only: off is the desktop's first state | @case-phone-app-mac-setting-desktop-only | desktop-only: the desktop stores the switch |
| `phone-app-mac-add-phone` | desktop-only: only the desktop shows a code | desktop-only: only the desktop shows a code to close | desktop-only: only the desktop shows a code that can fail or expire | n/a: a code is shown or not | @case-phone-app-mac-setting-desktop-only | n/a: a code lives in memory for five minutes |
| `phone-app-mac-devices` | desktop-only: only the desktop lists and removes phones | desktop-only: only the desktop asks before removing | desktop-only: only the desktop can fail to remove one | desktop-only: only the desktop says no phone is paired | @case-phone-app-mac-setting-desktop-only | desktop-only: the desktop stores the paired phones |
| `phone-app-pairing` | @case-phone-app-pair | n/a: pairing is the only screen until a Mac is paired | @case-phone-app-wrong-code @case-phone-app-removed | @case-phone-app-pair | @case-phone-app-pair @case-phone-app-removed | @case-phone-app-pair |
| `phone-app-home` | @case-phone-app-home | n/a: home only shows and opens things | manual: a first load the Mac refuses is shown by the page's `load-failed` demo | @case-phone-app-empty-module | @case-phone-app-home | @case-phone-app-offline |
| `phone-app-ideas-and-search` | @case-phone-app-capture-idea @case-phone-app-search | @case-phone-app-capture-idea | manual: a refused save needs the Mac to fail after pairing | @case-phone-app-search-empty | @case-phone-app-capture-idea @case-phone-app-search | @case-phone-app-capture-idea |
| `phone-app-ticket-moves` | @case-phone-app-move | @case-phone-app-move-cancel | @case-phone-app-move | n/a: a ticket always has its current state | @case-phone-app-move | @case-phone-app-move-cancel |
| `phone-app-starts` | @case-phone-app-start @case-phone-app-stop | @case-phone-app-start-cancel @case-phone-app-stop | @case-phone-app-start-blocked | n/a: the sheet always has a ticket | @case-phone-app-start @case-phone-app-failed | manual: a start that survives a restart needs a chat host |
| `phone-app-agent-chat` | @case-phone-app-reply | n/a: an unsent reply is simply left | @case-phone-app-failed | @case-phone-app-other-mac | @case-phone-app-reply @case-phone-app-failed | @case-phone-app-reply |
| `phone-app-answers` | @case-phone-app-question @case-phone-app-permission | n/a: a request waits until it is answered | @case-phone-app-question-closed | n/a: a request is there or not | @case-phone-app-question @case-phone-app-permission | manual: a request that survives a restart needs a chat host |
| `phone-app-conversations` | @case-phone-app-conversations @case-phone-app-conversations-live | n/a: the list only shows, folds and opens | manual: a first load the Mac refuses is shown by the page's `load-failed` demo | @case-phone-app-conversation-no-folder | @case-phone-app-conversations @case-phone-app-conversations-live @case-phone-app-conversation-answer | @case-phone-app-conversations @case-phone-app-conversations-offline |
| `phone-app-conversation-actions` | @case-phone-app-conversation-start @case-phone-app-conversation-rename @case-phone-app-conversation-stop @case-phone-app-conversation-close | @case-phone-app-conversation-refused @case-phone-app-conversation-close | @case-phone-app-conversation-refused @case-phone-app-conversation-no-folder @case-phone-app-conversation-close-refused | @case-phone-app-conversation-refused @case-phone-app-conversation-rename | @case-phone-app-conversation-start @case-phone-app-conversation-refused | @case-phone-app-conversation-refused |
| `phone-app-connection` | @case-phone-app-offline | n/a: there is nothing to cancel | @case-phone-app-offline @case-phone-app-needs-update | n/a: nothing shows while the Mac answers | @case-phone-app-offline | @case-phone-app-offline |

## Relevant code

- `studio/src/features/phone-link`: the Mac's **Ticketry on your phone** section, its code loop, copy, Tailscale command and the Apollo-backed `phone-link` row.
- `studio/src/runtime/phoneLinkSettings.ts` and `studio/src/runtime/desktopPhoneLink.ts`: the payload types and parsers, and the four `phone_link_*` desktop commands.
- `studio/src/shared/ui/PairedDeviceList.tsx`, `studio/src/shared/ui/CopyCommand.tsx` and `studio/src/shared/ui/StatusText.tsx`: the device list, copyable commands and status lines, shared with [Phone pairing](phone-pairing.md).
- `studio/src/features/studio/modals/SettingsModal.tsx`: when the **Phone** rail item shows, and which sections it holds.
- `studio/phone.html` and `studio/src/phone`: the phone page. Its `screens` and `sheets` read only `studio/src/phone/data/phoneData.ts`; `link` reaches the Mac; `demo` holds the invented data.
- `studio/src/phone/data/board/moduleConversations.ts` and `studio/src/phone/data/actions/conversationActions.ts`: which runs are conversations, joined with the Mac's list, and their writes. `studio/src/phone/parts/runSubject.ts` is what lets one agent screen serve tickets and conversations.
- `studio/src-tauri/crates/app/ticketry-phone`: the phone app's Rust shell, which holds the sign-in and makes every request.
- `studio/src-tauri/crates/surfaces/ticketry-phone-link`: the entrance on the Mac: pairing, paired phones, GraphQL, the live stream and chat runs.
- `studio/scripts/phone-dev.mjs`, `studio/scripts/phone-build.mjs` and `studio/vite.phone.config.ts`: the phone window, bundle and page server.
- `studio/scripts/phone-iphone.mjs` and `studio/src-tauri/crates/app/ticketry-phone/iphone`: the iPhone build, and the hand-written Xcode project around the Rust library.
- `studio/src/phone/parts/aboveKeyboard.ts`: keeps the reply box above an iPhone's keyboard.
- `studio/docs/adr/0018-the-phone-is-a-client-of-your-own-mac.md`: why the phone does not go through T3 Code, and the gaps left for later.

## Gotchas

- There are two phone apps. This is Ticketry's own. The T3 Code app pairs with the chat host, has its own list of phones and its own addresses; see [Phone pairing](phone-pairing.md).
- Settings suggests Tailscale port 8444. The T3 section offers 443 and 8443 for T3's server, and serving a second thing on a port replaces the first.
- Closing a code only hides it. There is no command to withdraw it, so it works until it is used, replaced, expires or the link is turned off. Five wrong tries also drop it, and Settings does not hear of that: the card stays until its time ends.
- Turning the link off, removing a phone and quitting Ticketry end that phone's open streams at once.
- The browser page keeps its sign-in in `localStorage`, which only browser development does. The app keeps it in its Rust process and an owner-only file, not yet in the Keychain.
- A paired phone may send any GraphQL operation; there is no allowlist yet.
- `TICKETRY_PHONE_LINK=1` turns the link on in the profile the adapter opened, and that choice is stored. Plain `bun run web` opens product data, so use `--temp-sqlite` or `bun run web:dev`.
- `TICKETRY_PHONE_LINK_CODE` belongs to the development adapter. The desktop app ignores it.
- The removed-phone case gives the phone a sign-in the Mac refuses, because removing a phone is a desktop command. Removal itself is covered by the crate's tests and the Settings tests.
- A phone and a Mac must speak the same protocol version, now 2: it went up because the phone asks for every module's conversations at once, which an older Mac refuses.
- Reading a chat wakes the resting chat host, and keeps it up for 20 s after each read.
- `?demo=` exists only on a development server. The demo data is not proof of anything about a real Mac.
