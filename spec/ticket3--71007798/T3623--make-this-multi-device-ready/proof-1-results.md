# Proof 1 results · CDN-3666

**Verdict: Proof 1 passes** for the person's own two Macs on installed T3 Code 0.1.15, with Full-access links. It does not yet cover Auto links (refused with `link_access`), restricted source scopes on 0.1.15, quitting T3 Code while Ticketry runs, or Macs that belong to different people; those rows are marked below.

**Transport passed in both directions.** On the installed T3 Code 0.1.15 pair, each Full-access link carried thirteen byte-exact echoes over one three-minute connection. The Mini also verified the listener-side session on a fresh MacBook connection. The verified T3 Connect route closed after 125 seconds of application-level silence. The remaining cases are below and in the [two-Mac checklist](two-mac-checklist.md#proof-1--cdn-3666).

| Setup | Mac A | Mac B |
| --- | --- | --- |
| Installed T3 Code server versions | 0.1.15 | 0.1.15 |
| Role and transport paths tested | Source and destination, Auto attempted and Full access passed | Source and destination, Full access passed |

## Readiness observations, 2026-12-10

These checks do **not** pass Proof 1:

- T3's linked-environment tool reports Chandy's Mac mini reachable from this
  Mac, with `access: auto`. The user's T3 Code Environments map shows a
  two-way Auto link between the MacBook Pro and the Mac mini, with LAN in
  use from the MacBook Pro.
- A delegated read on the Mini reported T3 Code Beta and its server at
  `0.1.15`, arm64, orchestration protocol 2.
- The Mini's default command sandbox refused a disposable loopback bind. The
  explicitly escalated retry bound `127.0.0.1:0` (port 56028), echoed an exact
  nonce, and closed the listener, accepted socket and client. It used no T3
  tunnel, Ticketry data or fixed T3 port.
- The Computer Use readiness delegate was cancelled after its app-access
  permission prompt could not be found. Subsequent readiness checks used T3
  tools and commands instead.
- Existing cross-device access to this T3 thread is observed; it does not
  establish Ticketry byte transport, proof of origin or embedded chat sign-in.
- Listener inventory found `http://127.0.0.1:3773` on each Mac. This Mac's
  T3 Code Beta listener is bound to loopback. The Mini's listener also binds
  IPv4 interfaces, but its Thunderbolt peer address is unverified. These are
  process-listener observations, with no requests sent to either server.
- At 04:21:05 UTC the probe verified the MacBook Pro's environment identity
  and server version. The local OAuth exchange returned HTTP 401 with no
  DPoP challenge. The probe stopped before requesting a Mini credential.
- The Mini's first listener for the manual attempt echoed a local test
  message on `127.0.0.1:62645` and expired at 04:31:09 UTC. The delegate
  verified a new loopback echo on `127.0.0.1:63093`, expiring at 04:56:43 UTC.
- After the T3 port refusal, the Mini delegate found the process absent at
  04:49:58 UTC and independently observed local connection refusal at
  04:50:32 UTC. A detached replacement on `127.0.0.1:64306` passed a byte-exact
  local echo after its launcher exited. It expires at 05:15:32 UTC.
- The listener for the hold check uses `127.0.0.1:50403`. After its launcher
  exited, it echoed two local 64-byte nonces on one socket with 16.255 seconds
  of silence between them. Its hard expiry is 05:32:37 UTC.
- The MacBook listener for the reverse check uses `127.0.0.1:61895`, with a
  hard expiry of 05:39:14 UTC. It passed a local 16.25-second silence test
  and another byte-exact echo after its launcher exited.
- On the Mini, the read-only link inventory reported the MacBook reachable
  with Auto access. This is a readiness observation. The reverse hold needs
  Full access and a manual run from the Mini.
- The user subsequently enabled Full access in both directions. At 05:21 UTC,
  the MacBook reverse listener still returned a local 64-byte nonce exactly.

## Live observations

| Observation | A to B | B to A |
| --- | --- | --- |
| Existing link access and pairing result | 04:24:52 UTC: `auto`, `reachable`; `pairClient: link_access` | Not run: the B to A link had already been raised to Full access for the reverse hold, so the Auto refusal could not be repeated without lowering it again. |
| Full-access comparison if needed | 04:47:39 UTC: `full-access`, `reachable`; `pairClient` issued a credential and the peer passed identity and protocol verification on HTTPS. | 05:23:48 UTC: with the reverse link on Full access, `pairClient` issued a credential and the MacBook passed identity and protocol verification. |
| No-DPoP redemption or OAuth challenge | Source sign-in and Mini client credential redemption succeeded without DPoP. | Source sign-in and MacBook client credential redemption succeeded without DPoP. |
| Baseline source and destination scopes and binary stream | Both sessions had `terminal:operate`. The 04:49:05 UTC upgrade returned HTTP 404 with `x-t3-tunnel-port-refused: 1`. The 05:05:35 UTC attempt echoed all 64 bytes, then the disposable listener closed after two seconds without traffic. With the fixed listener, 05:10:04–05:13:04 UTC: 13 × 64 bytes echoed exactly over one HTTPS-origin WebSocket, held 180 seconds, closed on request, exit 0. | Both sessions had terminal read and operate permissions. At 05:23:48–05:26:48 UTC, 13 × 64 bytes echoed exactly over one WebSocket. The receipt reported 180,033 ms and exit 0. |
| Restricted source scopes, destination terminal permission, tunnel result | Not run: needs a hand-run dial with `--source-scope` on the installed 0.1.15 pair; the scratch-server check below covers 0.1.14 only. | Not run: same reason. |
| Listener verifies one fresh RPC ticket against its local T3 Code | At 06:22 UTC the temporary receiver rejected the period separator before validating the ticket. The corrected Mini receiver on port 49752 recorded `validAccepted: true`. The matching source run received the greeting and echoed 64 bytes exactly at 07:06:39 UTC. The receiver log contains a single result with no timestamp. | Not run: needs a hand-run listener on the MacBook with the Mini as source. |
| T3 Connect idle duration, close and periodic-traffic comparison | At 07:06 UTC, the verified peer origin matched the Mini's reported T3 Connect tunnel hostname. After the initial echo, the connection closed after 125.006 seconds of application silence with WebSocket code 1006. The second echo scheduled at 130 seconds did not run. A periodic-traffic comparison on the same verified route is pending. | Not run: needs a hand-run `--idle 130` check from the Mini. |
| Destination T3 quit while Ticketry running and recovery | Not run: quitting the person's T3 Code is a hand step; agents may not stop it. | Not run: same reason. |
| Source T3 quit while Ticketry running and recovery | Not run: quitting the person's T3 Code is a hand step; agents may not stop it. | Not run: same reason. |
| Embedded non-loopback chat, sign-in and visible thread | At 06:19 UTC the MacBook paired with and verified the Mini. The Bun launcher failed to pass the URL to WebKit on stdin. The buffer-input fix passed offline. At 06:24 UTC a fresh pairing verified the Mini again and opened the WebKit proof process. Visible conversation and composer await confirmation. | The isolated WebKit launcher has been staged and compiled on the Mini. Live confirmation pending. |
| Different people, different T3 Connect accounts | Not run: both Macs belong to one person and one T3 Connect account; this needs a second person's Mac. | Not run: same reason. |
| Different people, without T3 Connect | Not run: needs a second person's Mac on the same network. | Not run: same reason. |

For each case record the date, observed result, route, versions and redacted evidence. Keep unavailable cases marked **Not run** and give the reason.

- Transport for tickets 14, 15 and 24 uses the authenticated T3 Code Preview connection. The installed Ticketry walkthrough exercised join, replication, and Move commands across the pair.
- Proof of origin (fixed for CDN-3679) — on first contact, the source mints a fresh RPC ticket through its own T3 Code, and the listener verifies it against its own identified local T3 Code before it sends the greeting. That admission stores a private pair key on both Macs; every later connection proves origin with fresh mutual challenges over that key. Installed evidence of the first step exists in one direction (A to B); `ticketry-board-link` tests both steps against disposable servers.
- Fallback if transport fails — private network only after its listener and pairing are specified.

## Opt-in scratch-server check · CDN-3679

**The default-scope source passed in both directions on pinned standalone T3 Code 0.1.14.** The restricted source could pair a client but could not obtain the destination Preview scope. Two private temporary homes enabled linked environments and each server owned its assigned numeric loopback listener. The stock CLI linked the environments with Full access using a scratch code on stdin.

Each direction used a fresh source session and a new peer pairing for every case. The restricted source requested `access:read access:write orchestration:read orchestration:operate`.

| Source OAuth request | Destination OAuth request | Source had `terminal:operate` | Destination had `terminal:operate` | Result in both directions |
| --- | --- | --- | --- | --- |
| Restricted | Scope omitted | No | No | Exchange accepted. Echo skipped. |
| Restricted | Explicit `terminal:operate` | No | No session issued | HTTP 400 `scope_not_granted`, without a DPoP challenge. Echo skipped. |
| Scope omitted | Explicit `terminal:operate` | Yes | Yes | Listener-side RPC verification and the 64-byte Preview echo passed. |

Run `bun scripts/t3-multi-device-proof/scratch-link.mjs --live /private/tmp/<release>/t3` with the standalone release extracted under `/private/tmp`. The script checks the executable against the repository pin, excludes ports 3773–3783, keeps credentials in private subprocess pipes, and removes both scratch homes and their processes on exit. The restricted Preview refusal makes the check exit 1 after collecting both directions. This run used no installed T3 process, profile or T3 Connect account. The installed T3 Code 0.1.15 restricted case remains untested.

**December 11 rerun on stock 0.1.15.** Both scratch directions reproduced the scope matrix above. The restricted source received `scope_not_granted` with no DPoP challenge when it requested `terminal:operate` for the destination. The default source passed listener-side verification and echoed 64 bytes in both directions. The scratch probe exited 1 for the two expected restricted refusals. This confirms why Board Sharing checks for `terminal:operate` alongside `access:write` before activation. [Verified upstream release](https://github.com/pingdotgg/t3code/releases/expanded_assets/v0.1.15)

### Native Board enrollment and replication

Two disposable Ticketry backends passed the opt-in Board tracer with the verified standalone T3 Code 0.1.15 release. The native adapter verified both environment identities, opened the T3 Preview connection, checked reciprocal admission for join, installed the Board and number grant, and exchanged public GraphQL edits both ways. The same-Mac run used only temporary profiles and loopback sockets. The installed two-Mac enrollment checklist is pending.

Build the `board_sync_tracer` test with `cargo test --manifest-path studio/src-tauri/Cargo.toml --no-default-features --test board_sync_tracer --no-run`. Run `bun scripts/t3-multi-device-proof/scratch-link.mjs --board /private/tmp/<release>/t3 /absolute/board_sync_tracer-<hash>` with the reported executable. This runs the single opt-in Board tracer and removes the scratch profiles and sessions on exit.

On December 11, the protocol-14 tracer from `bb424041` passed `confirms_join_and_replicates_both_ways_over_t3_preview` against two checksum-verified standalone 0.1.15 servers. Both ran on disposable loopback ports. The installed transport rows above retain their own results.

### Physical scratch recovery, December 11

The two physical Macs ran stock 0.1.15 servers with independent scratch homes and reciprocal Full-access links. The accepted peer origins were numeric loopback forwards over the private link. Both directions passed a 30-second hold with three 64-byte echoes and listener-side verification against the receiving Mac's T3 Code. In both directions, a restricted source session still obtained an authenticated destination session. The destination session lacked `terminal:operate`, and Preview refused the upgrade.

During an active MacBook-to-Mini hold, quitting the Mini's disposable T3 Code closed the stream with code 1006. The Mini's native Ticketry process continued serving its local Board for 81 seconds before the same T3 identity restarted. Each Mac edited a different ticket while disconnected. Both edits arrived on the other Mac after reconnect, the saved enrollment stayed in place, and the MacBook cleared the Mini's unreachable and Last known notices. These observations apply to the private scratch route. The earlier T3 Connect idle result remains the evidence for that service.

On the private route, one quiet 180-second interval ended with a second verified 64-byte echo. A separate direct MacBook-to-Mini tunnel stayed open when the MacBook's scratch T3 Code quit. The tunnel continued exchanging verified 64-byte echoes and closed normally at the end of its 60-second hold. The MacBook's native Ticketry process retained the same Board profile. The source and destination quit cases therefore have separate observations.

The Story accepts the installed Full-access baseline and these physical scratch cases for the supported path. The separate live probes against personal installed T3 Code or distinct T3 Connect accounts retain their recorded results and Not run rows.

### Remote chat sign-in

An isolated run on pinned T3 Code 0.1.14 used `peerLinks.pairClient` and redeemed a native bearer with exactly `orchestration:read`, `orchestration:operate`, and `access:write`. The destination issued a one-time chat token. Its browser-session endpoint redeemed that token, and its session endpoint reported only the two orchestration scopes on the browser cookie. The result verifies the credential flow. The installed walkthrough below covers rendering, thread visibility, and typing.

### Installed Ticketry walkthrough

With installed T3 Code 0.1.15, Chandy’s Mac mini joined Karthik’s MacBook Pro’s disposable Ticketry Board, received the test ticket, and displayed the MacBook’s live chat in its Ticketry tab. The MacBook displayed the Mini chat during the first reverse Move. Send to and Move here used the same enrolled Board connection, and one Retry settled after peer reachability recovered. The Mini later submitted one message into the MacBook-owned chat and displayed its exact reply, `CDN3623-REMOTE-TYPE`. The authoritative MacBook thread recorded one corresponding completed turn at 13:47:30 UTC. See the [installed walkthrough](two-mac-checklist.md#installed-walkthrough-2026-12-10).
