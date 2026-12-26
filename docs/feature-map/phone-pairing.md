# Phone pairing

Settings > Phone and iPad pairs the T3 Code phone app with this Mac's chat host, saves and checks the route a phone uses to reach it, and lists and revokes paired phones.

Surfaces: browser, desktop
Editions: pocock, core

## Sub-features

- `phone-pairing-route`: Choose **Tailscale or another address** or **T3 Connect**, save the phone address, and follow the numbered setup steps with copyable commands.
- `phone-pairing-address-check`: Report whether this Mac reaches its own chat host at the saved address, and block pairing when the address leads to another server.
- `phone-pairing-code`: Show a one-time pairing QR code for 5 minutes, check it until a phone pairs, and withdraw it when cancelled, replaced or left.
- `phone-pairing-devices`: List paired phones and revoke one after a confirm.
- `phone-pairing-host-not-ready`: Show the chat host's state, with the chat tab's own wording and actions, while it is not Ready.
- `phone-pairing-desktop-only`: Say in the browser that phone pairing needs the desktop app, and ask the desktop for nothing.

## How to get to it

Open **Studio settings** from the footer **Open Settings** button (or the `settings` keymap action, E by default), then choose **Phone and iPad** in the **Settings sections** tablist. This section appears in builds that offer chat (`chatAvailable()`); the tab, after **Global MCP**, also appears without chat when the desktop has a phone link. On desktop, Ticketry's own phone app comes first on the tab ([Phone app](phone-app.md)) and this section is headed **T3 Code on your phone** instead of **Phone**. See [Settings](settings.md).

## Prerequisites

Beyond the [index baseline](README.md), everything past the desktop-only sentence needs the desktop app with a supervised chat host (see [Agent chat](agent-chat.md)). Pairing and the device list need the host Ready. An address route needs a network path from the phone to this Mac (for example `tailscale serve`); Ticketry never changes network settings. T3 Connect needs the pinned `t3` signed in and linked through the listed commands. A real phone and the T3 app are needed for an end-to-end pairing; no automated test uses one.

## Expected behavior

- **Reading.** Opening the panel subscribes to `phone-connect-status`, then calls `phone_access_read`. Until the read answers, the panel shows the chat tab's **Checking the chat host…** line over a skeleton. A first `noChatHost.notStarted` keeps showing Checking and reads again after 5 s; a second one shows the host-off block. Other `noChatHost.*` reasons show their own sentence; a host that is not set up shows the chat host's install state with its Download action (Phase 5), and the panel reads again once the install completes or the host becomes Ready, keeping that block on screen (and the keyboard on it) while the read is out. `chatNotBuilt` says chat is not in this build, and any other failure says **Phone settings could not be read.** with **Retry**.
- **Attached launch (desktop, Phase 6 S8, D18).** When Ticketry was launched on the user's own T3 Code, every phone command answers `noChatHost.attached` before it looks for a chat host, so none lists, mints or revokes anything on that server. Once the install state reads `attached`, the panel shows only **Your phone pairs with T3 Code itself. In T3 Code, open Settings > Sharing & access.** under a lede that names T3 Code instead of this Mac's chat host. It shows no route, pairing code, device list or button. Before the install state is known, a read refused with `attached` shows the same sentence. Updated by hand (no desktop app was run).
- **Host not Ready.** The host block uses the chat tab's view (`chatTabStateView`), so its wording, delay and **Retry**/**Check again** action match the chat tab. The route stays editable; pairing and the device list are replaced by **Pairing and paired phones appear when the chat host is running.** When the host leaves Ready, a shown code is withdrawn once and focus moves to the host action; when it returns to Ready, the panel reads again. A warning install state uses the attention tone. While the install's numbers tick only their stable part is announced; when the clicked install button goes away the keyboard waits on the host block, then moves to the next state's button.
- **Route.** The radiogroup **How your phone reaches this Mac** switches at once: T3 Connect saves `{kind: "t3Connect"}`, and switching back saves the last address (`lastOrigin`) or clears the route. **Phone address** enables **Save** only after an edit; while it is edited the verdict is hidden and Pair says **Save the address first.** An invalid address is explained under the field (`aria-invalid`, focus returns to the field, the text is kept). A failed save says **The address was not saved.** with **Retry**. Saving the route withdraws any shown code.
- **Address check.** After a save or read with the host Ready, the verdict reads: reaches (steps collapse behind **Show setup steps**), could not reach (Pair stays enabled: the check proves only this Mac's reach), another T3 server, not a T3 server, or a different protocol; the last three block Pair with **This address does not lead to this Mac's chat host.** and offer **Check again**. Another T3 server puts the 8443 command first. A read with no verdict says **This Mac could not check this address. Check again.** Commands copy with **Copy: …**, show **Copied** for 2 s and announce **Command copied**; a refused clipboard says so and selects the command.
- **T3 Connect.** The status comes from the desktop's 60 s cache: **Checking T3 Connect…** shows until the background refresh event lands, then the line updates in place to linked, not linked, or **T3 Connect status could not be read.** with **Check again**. While the host is not Ready the desktop does not check, and the line says **T3 Connect is checked when the chat host is running.** without **Check again**; when the host turns Ready it shows **Checking T3 Connect…** until the read on Ready answers. Step 3 is **Restart chat host**, confirmed inline (**Keep** is focused; Escape keeps); after the host is Ready again the panel says **Chat host restarted.** and reads again; the restart invalidated the cache, so that read shows **Checking T3 Connect…** and **still not linked** appears only from the refresh event that follows. A refresh still running when the restart came is never stored or reported: it runs again only for a read made after the restart, and otherwise ends silently.
- **Pairing code.** **Show pairing code** (focusable when blocked, with the reason beside it via `aria-describedby`) calls `phone_pairing_create` and shows only the QR image on a white tile, with a countdown that turns to **Expires soon** under a minute and announces each minute. The code is checked every 4 s, at most 80 times, one check at a time; checks pause while the page is hidden and run once on return. Paired removes the code, says **Phone paired.**, focuses it and highlights the new row for 3 s. One final check runs at expiry. A final check that finds the link still open withdraws it and says the code expired; a final check that fails withdraws it, says **This code expired, and Ticketry could not confirm whether a phone paired with it.**, and reads the overview again so a phone that paired in the last seconds is listed. Expiry, a code withdrawn elsewhere and failures each have their own sentence and a **Show a new code**/**Try again** button. **Cancel code**, a route save, the host leaving Ready and leaving the panel each withdraw the code once. `addressNotUsable` reads the overview again and focuses the verdict. The pairing link never appears in text, the DOM or logs; there is no copy-link button.
- **Paired phones.** A named list (**Paired phones**) shows each phone's type, OS and browser, paired date and last connection. **Revoke <name>** asks in the row, focusing **Keep**; a revoke removes the row, says **Phone revoked.** (or **This phone was already removed.**) and focuses the next **Revoke** or the heading. A revoke that returns no list removes just that row. A failed revoke keeps the row with **Retry** and **Keep**; a failed list read shows **Paired phones could not be read.** with **Retry**. The footnote gives the pinned `auth connect-device` command for T3 Connect phones, which this list does not show.
- **Escape.** Escape inside a confirm strip keeps it and does not close Settings (`data-escape-local`).

## Verifying it

| Existing coverage | What it establishes | Narrow command |
| --- | --- | --- |
| `studio/src/features/phone-pairing` (its `*.test.ts` and `*.test.tsx` files) | Copy, guide commands, store revisions, the code loop (overlap, cap, visibility, withdraw-once), and every row of the Route, Pair and Paired phones state tables over a fake desktop runtime. | `bun run --cwd studio test src/features/phone-pairing` |
| `studio/src/runtime/phoneAccess.test.ts`, `studio/src/runtime/desktopAgentChat.test.ts` | Payload parsing (SVG-only QR, nullable revoke devices, `lastOrigin`, connect events) and command arguments. | `bun run --cwd studio test src/runtime/phoneAccess.test.ts src/runtime/desktopAgentChat.test.ts` |
| `studio/src/test/overhaulPhonePairingAcceptance.test.tsx` | overhaul-936 pair from the footer through Settings; 937 withdraw once on host failure; 938 revoke confirm, success and failure; 944 an attached launch shows the T3 Code sentence and calls no pairing or device command (its Rust half is `phone_commands_tests.rs`). | `bun run --cwd studio test src/test/overhaulPhonePairingAcceptance.test.tsx` |
| `studio/src-tauri/crates/execution/ticketry-chat-host` (`phone_*` tests) | Route storage, address verdicts, pairing, devices, QR and T3 Connect status against a fake `t3`. | `cargo test --manifest-path studio/src-tauri/Cargo.toml -p ticketry-chat-host phone` |
| `studio/src-tauri/crates/app/ticketry-desktop/src/agent_chat` (`phone_*` tests) | The six desktop commands, the pairing slot and the connect cache. | `cargo test --manifest-path studio/src-tauri/Cargo.toml -p ticketry-desktop --features agent-chat phone` |

Manual desktop check: open Settings > Phone and iPad in a desktop build with the chat host Ready, save an address, show a code and cancel it, and revoke a test phone. A real phone scan is not automated.

## End-to-end suite

Suite: studio/e2e/features/phone-pairing.spec.ts

Browser development never runs the supervised chat host, so the browser reaches only the entry point and the desktop-only sentence. Every other cell is desktop-only.

| Sub-feature | Success | Cancel | Error | Empty | Entry points | Persistence |
| --- | --- | --- | --- | --- | --- | --- |
| `phone-pairing-route` | desktop-only: needs the supervised chat host, which browser development never runs | desktop-only: needs the supervised chat host, which browser development never runs | desktop-only: needs the supervised chat host, which browser development never runs | desktop-only: needs the supervised chat host, which browser development never runs | @case-phone-pairing-open-from-settings | desktop-only: needs the supervised chat host, which browser development never runs |
| `phone-pairing-address-check` | desktop-only: needs the supervised chat host, which browser development never runs | desktop-only: needs the supervised chat host, which browser development never runs | desktop-only: needs the supervised chat host, which browser development never runs | desktop-only: needs the supervised chat host, which browser development never runs | @case-phone-pairing-open-from-settings | desktop-only: needs the supervised chat host, which browser development never runs |
| `phone-pairing-code` | desktop-only: needs the supervised chat host, which browser development never runs | desktop-only: needs the supervised chat host, which browser development never runs | desktop-only: needs the supervised chat host, which browser development never runs | desktop-only: needs the supervised chat host, which browser development never runs | @case-phone-pairing-open-from-settings | desktop-only: needs the supervised chat host, which browser development never runs |
| `phone-pairing-devices` | desktop-only: needs the supervised chat host, which browser development never runs | desktop-only: needs the supervised chat host, which browser development never runs | desktop-only: needs the supervised chat host, which browser development never runs | desktop-only: needs the supervised chat host, which browser development never runs | @case-phone-pairing-open-from-settings | desktop-only: needs the supervised chat host, which browser development never runs |
| `phone-pairing-host-not-ready` | desktop-only: needs the supervised chat host, which browser development never runs | desktop-only: needs the supervised chat host, which browser development never runs | desktop-only: needs the supervised chat host, which browser development never runs | desktop-only: needs the supervised chat host, which browser development never runs | @case-phone-pairing-open-from-settings | desktop-only: needs the supervised chat host, which browser development never runs |
| `phone-pairing-desktop-only` | @case-phone-pairing-browser-desktop-only | n/a: the desktop-only state has no operation to cancel | n/a: the browser makes no phone request that could fail | @case-phone-pairing-browser-desktop-only | @case-phone-pairing-open-from-settings @case-phone-pairing-browser-desktop-only | n/a: the browser state reads and writes nothing |

## Relevant code

- `studio/src/features/phone-pairing`: the Phone panel, route and address sections, pairing code loop, paired phone list, copy and the Apollo-backed `phone-access` store. The device rows, copyable commands and status lines are shared with [Phone app](phone-app.md) from `studio/src/shared/ui`.
- `studio/src/runtime/phoneAccess.ts`, `studio/src/runtime/desktopPhoneAccess.ts`, `studio/src/runtime/desktopAgentChat.ts` and `studio/src/runtime/desktopRuntime.ts`: payload types and parsers, the six `phone_*` commands and the `phone-connect-status` event.
- `studio/src/features/studio/modals/SettingsModal.tsx` and `studio/src/features/studio/modals/SettingsRail.tsx`: the **Phone** rail item and the Escape exemption for confirm strips.
- `studio/src-tauri/crates/app/ticketry-desktop/src/agent_chat`: `phone_commands.rs`, `phone_pairing_slot.rs`, `phone_connect_cache.rs` and `phone_payloads.rs`.
- `studio/src-tauri/crates/execution/ticketry-chat-host/src`: `phone_access.rs`, `phone_route.rs`, `phone_address_check.rs`, `phone_pairing.rs`, `phone_devices.rs`, `phone_qr.rs`, `phone_app_pin.rs` and `t3_connect_status.rs`.

## Gotchas

- This is the T3 Code app. Ticketry's own phone app pairs separately, with a typed code and its own list of phones; see [Phone app](phone-app.md).
- No real-phone case has run: pairing, scanning and revoking are proven against a fake `t3` and a fake desktop runtime only.
- The App Store version of the T3 app is not checked; the panel states the protocol and the T3 server version the pin was checked for.
- Phones approved through T3 Connect (`auth connect-device`) are not listed here; the footnote gives the command instead.
- The address check proves only that this Mac reaches its own chat host at the address. **This Mac could not reach this address** does not block pairing, because the phone's network may differ.
- The T3 Connect status is cached for 60 s. Restart chat host invalidates the cache (`agent_chat_host_restart`), so the panel's read on Ready starts a refresh, and a refresh already running reruns; **still not linked** comes from that refresh's event. Restart does not restart a sidecar the host adopted rather than started.
- Quitting Ticketry does not withdraw a shown code; it expires on its own after 5 minutes.
- Related: [Settings](settings.md), [Agent chat](agent-chat.md).
