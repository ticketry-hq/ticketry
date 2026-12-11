# Conversation phase of Move

[Proof 2](proof-2-results.md) showed that T3 Code 0.1.15 starts a turn during native import before Ticketry can attach the verified checkout and tools. On 2026-12-10 the person chose the linked fresh-chat fallback. Installed two-Mac acceptance is pending.

1. The source binds the operation UUID to the selected chat, its ticket, and the destination Mac. It checks that all local chats sharing the source worktree are idle. A source journal serializes Move attempts for the ticket. T3 Code and external Git can still change the source, so Ticketry rechecks before launch and before source settlement.
2. [Move code](move-code.md) sends the exact ticket branch through Git. The destination checks the checkout against the stored branch and commit before composing its chat launch.
3. The destination uses the ordinary ticket launch to attach its run-scoped tools before sending the first message. This message contains the current ticket context and a credential-free link to the exact original chat on the enrolled T3 Code environment. The launch transaction stores the original identity and Workflow or Added mark.
4. After observing the successful local launch effect, the destination answers with the durable run and thread identities. The source records its moved outcome and runs ordinary tool cleanup, preserving its readable thread. A lost reply can be recovered from the exact receipt without asking the destination to start again.

The request and receipt contain identities, branch, commit and observations. Each Mac resolves provider authority and filesystem context locally. A definitive destination launch failure leaves the original run available, shows the reason and lets the person confirm a new attempt. An uncertain outcome keeps the recorded operation for Retry. If the original already ended independently, Ticketry records the confirmed destination and keeps the original end reason. If source authority changes after the destination confirms, Ticketry reports that the original is still running.

## Native handoff experiment

- The tested `threadHandoff.start` request identifies the source thread, destination environment and destination project. T3 allocates its own handoff ID and records the source as departed during that call. The source projection then points to the destination thread, and the earlier history remains readable. Ticketry cannot keep that thread live while it verifies the new worktree or settles its own run rows. The current source-live promise for every failure therefore depends on a different provider boundary or an explicit decision to treat post-RPC uncertainty as an in-progress Move. A production retry would first read both authoritative projections and use the durable intent instead of issuing another start.
- T3 created a new worktree in both cases. It checked out a detached HEAD when the named branch was already checked out. It used the named branch when no worktree held it. The current Move code receiver creates a named destination checkout when one is absent, which can occupy the branch before T3 arrives and leave two worktrees. Verify the actual T3 checkout against the receipted repository and commit before choosing the adoption path. The current Ticketry checkout identity requires a named branch. Verify installed behavior with both scratch setups before choosing how to represent an adopted detached checkout and how to handle the untouched existing checkout.
- Read-only eligibility and landed-checkout verification can be developed behind the guard. An isolated test can cover known T3 departure before local settlement with the fence still held. The production transport should expose only conversation Move, with code preparation and receipt verification inside the operation.

### Tested provider seam

Ticketry's source adapter claims one send per source T3 environment and thread in a private, durable receipt before calling `threadHandoff.start`. The receipt binds the Board operation, source thread, destination environment and destination project. T3 allocates its own handoff ID. An uncertain reply leaves the receipt pending. A retry reads the source projection and recovers a matching departure or confirmed refusal without another Start. A source projection with no new handoff after a lost reply leaves the result pending.

The destination adapter reads the exact landed thread in the intended local T3 project. It gives the destination checkout path and optional branch to the local adoption authority. Once the Worktree owner verifies the tracked Ticketry checkout, the adapter can rebind the same T3 thread using the landed path and branch as a compare-and-set precondition. It verifies the resulting path and branch. If a lost reply leaves the preimage intact, it replays the saved command ID and payload under T3’s command receipt. Both checkouts are retained. Run publication, source fence settlement, and installed two-Mac acceptance remain separate.

The destination resolves the T3 project from its canonical local Module folder. After the destination run authority prepares the continuation, the provider adapter checks that its run owns the exact imported thread, installs its run-scoped Ticketry MCP server, and verifies the thread override before publication. The source eligibility read requires an open exact thread, final runs and resolved runtime requests.

### T3 0.1.15 starts a provider turn during handoff

The supported `threadHandoff.start` request can select a destination project or accept an agent’s pending handoff request. Its schema has no option to skip the destination turn. The server always sends a continuation prompt with the import. It uses the accepted request’s prompt when present and supplies a default otherwise. Source MCP overrides and credentials are absent from the import payload. [Start RPC schema](https://github.com/pingdotgg/t3code/blob/v0.1.15/packages/contracts/src/rpc.ts#L1048-L1058) [Source handoff](https://github.com/pingdotgg/t3code/blob/v0.1.15/apps/server/src/peer/handoff/ThreadHandoff.ts#L410-L443)

The destination imports the history and dispatches the prompt with `start_immediately` under an import-specific command ID. The underlying import service can skip dispatch when the prompt is absent, but the supported handoff always supplies it. The import can succeed even if the turn fails to start. A successful handoff, preserved transcript, and later worktree rebind therefore leave two criteria unverified for that first turn. It may already run in T3’s temporary checkout before Ticketry binds the verified worktree, and it may begin before the destination run’s Ticketry tools are available. The approved fresh-chat path uses ordinary ticket launch to establish that ordering. [Destination import](https://github.com/pingdotgg/t3code/blob/v0.1.15/apps/server/src/orchestration-v2/ThreadImportService.ts#L231-L278)

## Studio interaction

The former Move flow started immediately from a ready Mac and replaced the original tab when the destination arrived. The linked fresh-chat flow explains the result before sending the request and gives each run its own tab.

Reuse the [shared modal](../../../studio/src/shared/ui/ModalSurface.tsx), [folder chooser](../../../studio/src/features/board-sharing/RequiredModuleFolder.tsx), and [chat tab naming](../../../studio/src/features/agent-chat/taskChatRuns.ts). The existing runtime contract carries target readiness and authoritative run identities. Studio adds a confirmation and follows the verified destination once when the original still has the workspace selection.

| State | What the person sees and can do |
| --- | --- |
| A Mac is ready | Move here or Send to names the destination. The confirmation explains that the new chat opens with a link to the original, which remains readable. Cancel returns to the action. |
| This Mac needs a folder | Confirm before choosing a checkout or cloning. Cancelling folder setup leaves the original open. An invalid checkout leaves the chooser open with its error. |
| A Mac is unavailable | The action is disabled and the reason is visible. |
| Move in progress or reply unconfirmed | The status announces progress. Retry checks the same operation when the outcome is unknown. |
| Refusal after code copy | The feedback names the Mac that received the code. Retry checks the same operation when it can still complete. If the destination recorded a failed launch, choosing the Mac again asks for a new confirmation. |
| Both worktrees changed | The original remains live. The recovery prompt names both Macs and asks the local chat to preserve both worktrees. |
| Move confirmed | The fresh chat has its own run name and the original remains readable. Studio follows the verified destination once if the original is selected in the active workspace. A selection elsewhere is respected. |
