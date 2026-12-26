# ADR 0018 · The phone is a client of your own Mac

Decided by the user on 2026-12-23 (CDN-3980).

A phone app in this repository manages tickets and directs agents. It keeps no
board of its own: it is a client of one Mac, through an entrance and a pairing
that Ticketry owns, and Ticketry draws the agent's chat on it.

This amends the rule that remote use goes only through T3 Code: CDN-3623
decisions 2, 18, 20 and 21, hive decisions H2 and H3, and chat decisions D3 and
D5. Those keep their force between Macs. A Mac still joins another Mac only as a
peer over T3 Code. The T3 phone app and its pairing stay as they are.

## The entrance

The phone link (`ticketry-phone-link`) listens on `127.0.0.1:45210`, runs inside
the desktop app and is off until the person turns it on in Settings > Phone and iPad. It
serves Ticketry's GraphQL, the live status stream, and starting, reading and
answering a chat run. It also serves the files of a ticket's documents and its
attachments, read only, within the same folders and with the same refusals as the
desktop's own document scheme. The page gets them through a private scheme of the
app's Rust process, which adds the sign-in. It has no window dependency, so a host
without a window can serve it later.

It binds loopback only. A phone elsewhere reaches it through something the person
runs, such as `tailscale serve`. Ticketry shows that command and never runs it.

A phone pairs once, with a typed code that lasts five minutes. Each phone has its
own sign-in. The Mac keeps only its hash, and removing a phone ends its open
streams. The app's Rust process holds the sign-in; the page never sees it.

## What a paired phone may do

A paired phone can do what the person can do at the Mac, including telling an
agent to run commands. The user was told so and agreed. The phone and the Mac's
Settings both say it before pairing. Phone edits are recorded as that Mac's
person.

Work starts only on the paired Mac. Agents on another Mac are shown, not
steered.

## Addition: the iPad

Decided with the iPad app (CDN-4101).

An iPad counts as a phone. The same app installs on both, an iPad pairs the same
way and has the same rights, and the window's width alone decides what it draws.
Which modules are open on an iPad is its own record. It changes nothing on the
Mac.

A paired device may now do Git work on its Mac: commit, push, open a pull
request, merge, and create or discard a worktree. The user decided that merging
is allowed. It asks for confirmation, and runs through the Mac's own checks.

Creating a worktree from an iPad also asks whether its folder is trusted. On yes,
the Mac writes that trust into the settings of each agent that is turned on, as
its own window does. The device names a ticket. The Mac finds the worktree itself,
so a paired device cannot have any other folder trusted this way.

The link also serves a ticket's documents and attachments, so that a design with
its scripts and images can run on the iPad. It serves these files read only, to
a signed-in device, and only from the ticket's own folder and attachments.
Edited text goes through the Mac's existing guarded save. Files made the
protocol version rise, so the Mac and the app are updated together.

## Known gaps, for later

- The phone's sign-in is in an owner-only file, not the Keychain.
- A paired phone may send any GraphQL operation. There is no allowlist.
- Pairing is by typed code. The iPhone build already knows its Mac's address, so
  only the code is typed; there is no QR code.
- Agents on T3's host can still use the global Ticketry MCP server (question Q8 in
  the [chat host plan](../../../docs/plans/2026-12-07-t3-chat-host-plan.md), an
  accepted risk). A phone that directs such an agent has that reach too.
