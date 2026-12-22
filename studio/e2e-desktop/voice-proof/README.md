# CDN-3935 desktop voice proof

This is the integration gate for CDN-3933. It is available only in a macOS
`desktop-acceptance,agent-chat` build with a disposable development endpoint.
The regular Ticketry app has no new control. [Handoff binding](HANDOFF.md)
explains how a single short-lived subscription app-server links an actual
realtime handoff to a tool turn without relying on event order.

## What the proof exercises

The [desktop driver](../../src-tauri/crates/app/ticketry-desktop/src/agent_chat/acceptance_driver/voice.rs)
opens the fixture through Ticketry's chat selection and route guard. After
T3 mounts its editor, the driver checks the run, generation, label, route,
visibility, endpoint and thread. A private Unix socket in a temporary directory
lets the test runner recheck the selection and use fixed media operations in
the main Studio WKWebView. The T3 page receives no new command surface.

[Studio media](../../src-tauri/crates/app/ticketry-desktop/src/agent_chat/acceptance_driver/voice_media.js)
uses WebRTC, the events channel and macOS synthesized speech. It measures
inbound audio with Web Audio and mutes the speaker during unattended runs.
This does not exercise physical microphone permissions or human listening.
The proof reads only short fixture chats and starts from idle. Any missing
history disqualifies the fixture. The desktop run map is a fixture. No real
ticket, production data directory or existing user chat is needed.

## Results on 2026-12-22: the gate passes

Claude ran first, then Codex. Both runs exited 0 with the same script on
Ticketry Pocock, macOS arm64, T3 0.1.14 in desktop mode (disposable development
endpoint) and Codex CLI 0.177.1, using subscription WebRTC with no API key.

| | [Claude](evidence/2026-12-22-claude.json) `claude-haiku-5-5` | [Codex](evidence/2026-12-22-codex.json) `gpt-6-luna` |
| --- | --- | --- |
| Both isolation preflights | passed, 0 MCP tools | passed, 0 MCP tools |
| Spoken discussion | correct, audible, nothing posted | correct, audible, nothing posted |
| Explicit request | one matching user message | one matching user message |
| Spoken receipt | exact phrase, audible | exact phrase, audible |
| New reply | completed, settings unchanged | completed, settings unchanged |
| Spoken follow-up | named the agent's color, audible | named the agent's color, audible |
| Stop | media released in 74 ms, relay exited | media released in 55 ms, relay exited |

A separate T3 read confirmed the posted text, author, model and approval mode in
both chats. The disposable repository was unchanged. `audioTimeline` in each file
records inbound energy through the call, so each answer can be matched to sound.

Attempts that did not count, all on Claude:

- One reached a correct last answer, then the app was killed. Another session's
  build had relinked `target/debug/ticketry` in the shared checkout while it ran.
  The harness now launches a private copy.
- One exited 0, but almost no audio energy was measured for the discussion answer.
  The gate did not check that answer, so the run was rejected. It now requires new
  audio energy for the discussion and for the follow-up. The next run passed, but
  a single late reading left the receipt's audio marginal. The timeline was added
  because of that.
- Two were refused at startup with "relay tools unavailable": the preflight turn
  completed without reporting its tool surface. Nothing was connected or sent. The
  cause is not known and it did not recur. In the same period one separate startup
  check timed out on a `serverOverloaded` error for the relay model. Production
  needs a clear Retry for a refused or overloaded startup.

The relay model matters to isolation. With the same flags, `gpt-6-luna` as the
*relay* exposes `collaboration.spawn_agent` and related tools, which the surface
check refuses. The relay stays on `gpt-5.6-luna`, which the Codex catalog now
describes as a legacy model. Changing it needs new isolation flags and a new proof.

### Earlier results, 2026-12-20

The Claude account then in use was refused by Claude Code (HTTP 403, also outside
Ticketry), so [Claude](evidence/2026-12-20-claude.json) had no answer to discuss.
[Codex](evidence/2026-12-20-codex.json) lacked a verified spoken receipt.
[A receipt experiment](evidence/2026-12-20-duplicate-handoff.json) produced two
handoff IDs for one utterance, which led to the limit of one handoff per capture.
[Codex after that guard](evidence/2026-12-20-codex-receipt.json) passed.

### Not covered here

Input was synthesized speech and output was muted, so no person listened and no
physical microphone was used. The run map is a fixture: no production ticket or
standalone Conversation was opened. The Core edition and attached hosts were not
run. Those belong to CDN-3936 and CDN-3941.

## Run offline

From the repository root with Node 22 or newer, run

```sh
node --test studio/e2e-desktop/voice-proof/tests/*.test.mjs
```

The scripted stdio peer and in-process T3 fake require no credentials.

## Run live

Use a signed-in ChatGPT account with Codex realtime access, an active Claude
subscription, and the pinned T3 0.1.14 executable. This uses subscription
turns. Run from the repository root. Set `VOICE_T3_EXECUTABLE` to the absolute
path of the verified executable. The proof uses loopback port 47991 by default.
Use the same private scratch directory for the server and the harness.
The T3 server uses the Claude account selected by `CLAUDE_CONFIG_DIR`
when it starts. If other sessions build in this checkout, also set
`CARGO_TARGET_DIR` to a scratch folder for both the build and the harness. Set
`VOICE_DEBUG=1` to print event types and local error text on the console. They
are never written to the evidence.

```sh
export VOICE_STATE_DIR="$(mktemp -d /private/tmp/voice.XXXXXXXX)"
export T3CODE_HOME="$VOICE_STATE_DIR/t3home"
mkdir "$T3CODE_HOME" "$VOICE_STATE_DIR/repo"
git init -q "$VOICE_STATE_DIR/repo"
git -C "$VOICE_STATE_DIR/repo" commit -q --allow-empty -m init
TICKETRY_AGENT_CHAT=1 node --input-type=module -e 'import {buildDesktopAcceptance} from "./studio/scripts/desktop-acceptance-build.mjs"; await buildDesktopAcceptance()'
"$VOICE_T3_EXECUTABLE" serve --port 47991 --host 127.0.0.1 --base-dir "$T3CODE_HOME" --no-browser --mode desktop "$VOICE_STATE_DIR/repo" >"$VOICE_STATE_DIR/server.log" 2>&1 &
voice_server_pid=$!
"$VOICE_T3_EXECUTABLE" auth session issue --json --base-dir "$T3CODE_HOME" >"$VOICE_STATE_DIR/session.json"
proof=studio/e2e-desktop/voice-proof
node "$proof/seed.mjs" claudeAgent claude-haiku-5-5
```

Wait for the initial run to finish. Use the thread ID printed by the seed
command in place of the placeholder. Repeat with a new fixture for each attempt.

```sh
node "$proof/harness.mjs" <claude-thread-id> claude
node "$proof/seed.mjs" codex gpt-6-luna
node "$proof/harness.mjs" <codex-thread-id> codex
kill "$voice_server_pid"
```

Review only the redacted `evidence-claude.json` and `evidence-codex.json` in
the scratch folder. A failed destination run is never counted as an answer.
A successful check requires private discussion, one matching T3 message, a
spoken receipt, unchanged thread settings, recall of a detail selected by the
destination, local release and relay exit. Discard the scratch folder after
stopping the disposable server. Never stop processes by name. The resident
Ticketry title reader uses the same executable as the isolated proof relay.
