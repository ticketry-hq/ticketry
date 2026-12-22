# Binding a spoken delegation to one T3 request

The 2026-12-19 proof could see a realtime handoff, but Codex 0.177.1 never associated it with the automatic turn on the ephemeral voice thread. The original failed evidence remains useful for that path.

## Revised proof

The desktop harness starts a single disposable app-server with two independently checked ephemeral threads. Both have empty execution environments, no workspace roots, read-only sandboxes, no network inside the sandbox, no approvals and no usable MCP services. The host checks each preflight's actual code and result using the raw call ID, thread ID and turn ID. A result from a different call cannot satisfy the check. The media thread has no Ticketry tools. The tool thread has only the bound read and send capabilities.

1. The media thread runs realtime with client-managed response forwarding. Its automatic Codex turns cannot send anything to T3. The host ignores transcript completions, shutdown tails and automatic turn notifications when granting authority.
2. On a realtime handoff request from the current media thread, the host reserves its handoff and item IDs. Duplicate notifications have no effect. Conflicting identities revoke the call. Each synthetic utterance also has one local capture ID. A second handoff cannot consume that same capture, even if its server IDs differ. This additional limit never grants permission to send on its own. A continuous microphone needs an equivalent source boundary before rollout.
3. The host reads the selected chat again and submits the current spoken request and attributed context to the tool thread via `turn/start`. It binds the returned turn ID to that specific request by the JSON-RPC response ID. It never associates an arbitrary next turn with a previous event. A second delegation waits for completion to avoid steering an existing tool turn.
4. The host accepts a dynamic operation only while connected and only for that exact live tool thread and turn. A request arriving before the RPC reply waits for the binding. T3 delivery remains serialized and deduplicated by the original handoff ID.
5. The tool receives the delivery status. The host uses `thread/realtime/appendText` on the originating media thread to request a fixed spoken receipt chosen from the actual T3 outcome. Only fixed host text enters that developer instruction. Discussion on a tool turn uses its final answer through `thread/realtime/appendSpeech`. A new T3 reply is filtered through the same visible projection as the initial context and attributed to the assistant.

## Reproduction and evidence

Run the [harness](README.md) for live evidence or its offline suite for deterministic coverage. [Host handoff tests](tests/hostHandoffs.test.mjs) cover early and stale tool requests, duplicate and conflicting event identities, automatic media turns, and intentional repetition. [Startup tests](tests/relayStartup.test.mjs) cover rejected account types, effective permissions, MCP status and falsified preflight output.

An isolated startup check on 2026-12-20 used codex-cli 0.177.1 on macOS arm64 with a signed-in ChatGPT account and two ephemeral `gpt-5.6-luna` contexts. Both preflights passed on their first attempt. Each had zero workspace roots and three disabled MCP entries with zero tools and resources. The media context exposed neither Ticketry operation, and the tool context exposed both. This check stopped before realtime and T3 dispatch.
