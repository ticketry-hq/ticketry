# Proof 2 results · CDN-3692

**Decision, 2026-12-10.** The person chose the linked fresh-chat fallback. Ticketry starts a new chat in the verified destination worktree, attaches its ticket tools before the first turn, and links to the readable original. The installed Ticketry walkthrough verified the fallback in both directions, including Move here after reconnection. See the [recorded walkthrough](two-mac-checklist.md#installed-walkthrough-2026-12-10).

**Acceptance decision, 2026-12-11.** The standalone T3 Code thread handoff against the person's installed pair is retired from CDN-3623. The checked 0.1.15 release established why Ticketry uses the linked fresh-chat fallback, and that product path has run on both Macs. The installed standalone experiment remains recorded as **Not run**. The procedure is retained as [optional research](two-mac-checklist.md#proof-2--cdn-3692).

Local Git preflight passed with a synthetic one-file repository on 2026-12-10. The fixture at `/private/tmp/ticketry-proof-2.vmNgwC` uses a local bare origin. Both `proof-2-existing` worktrees were clean and at their upstream commit `318fabaac22ad63cba7ab65fbba3e7f694a43da9`, with zero commits ahead and an empty diff. The source `proof-2-new` worktree had the same clean baseline, and the destination had fetched the branch without checking it out. The fixture's seed bundle contains the three branch refs for setup. The T3 Code handoff bundle and installed move behavior still need a live observation.

| Observation | Existing destination worktree | Destination without a checked-out worktree |
| --- | --- | --- |
| Source and destination versions | Pending | Pending |
| Clean source, pushed branch and matching remote HEAD | Not run | Not run |
| Source commit count ahead of upstream | Not run | Not run |
| Destination worktree and HEAD before the attempt | Not run | Not run |
| T3 Code's outcome without any user code delta and any bundle evidence | Not run | Not run |
| Existing worktree selectable and actually used | Not run | Not run |
| Additional destination acceptance required and when | Not run | Not run |
| Destination conversation ID, marker and actual workspace | Not run | Not run |
| Source conversation and worktree after move or refusal | Not run | Not run |

**Decision for ticket 30: use the approved linked fresh chat.** The original decision considered three outcomes.

- The conversation lands in the already tracked worktree.
- T3 Code creates its own usable worktree and Ticketry adopts it.
- Neither path works. Put the linked new-chat fallback to the person before ticket 30 starts.

## Isolated T3 Code 0.1.14 check

Both cases passed on 2026-12-10 using two pinned standalone T3 Code 0.1.14 servers on isolated loopback ports, protocol 2, with reciprocal Full access. The fixture registered separate clones of a local bare origin and selected the destination project explicitly by ID. T3's onboarding importer imported one synthetic conversation with two messages in each case. Providers could not execute. The test called the same handoff RPC as the T3 Code web UI and first opened a destination client after the source reported departure.

| Observation | Existing destination worktree | Destination without a checked-out worktree |
| --- | --- | --- |
| Source branch and pushed HEAD | `scratch-move` at `157430dd8bd29b5365d029d9f5ab361fff4dbc1e`, clean and exactly at upstream | `scratch-move` at `eac958f0326d9d8b2cbda18b4841a4ea0b243da3`, clean and exactly at upstream |
| Destination before the move | Matching clean worktree at the same branch and commit | Branch fetched at the same commit |
| Destination conversation | Both original messages present, with no destination user action | Both original messages present, with no destination user action |
| Destination checkout | New detached worktree, clean at the pushed HEAD. Original branch worktree stayed clean and unchanged. | New worktree on `scratch-move`, clean at the pushed HEAD |
| Source after the move | Conversation marked departed with a destination thread ID. Its two messages and clean worktree remained. | Conversation marked departed with a destination thread ID. Its two messages and clean worktree remained. |

Run `bun scripts/t3-multi-device-proof/scratch-link.mjs --move <pinned-binary>` for a destination without a checkout and use `--move-existing` for a destination with a matching checkout. Use a verified standalone binary under `/private/tmp`.

The successful runs used approved loopback access after the sandbox initially refused to bind. An early run imported zero threads because T3 excludes its own state directory from conversation import; the passing fixture keeps the repositories and source worktree outside that directory. The installed two-Mac checklist and bundle observations remain pending.

The source reported departure before Ticketry could verify or adopt the actual destination checkout. In the existing-worktree case the original named checkout and T3's detached checkout both remained registered. Ticketry's code receiver would also create a named checkout before T3 runs when the destination starts without one. The two-Mac check should record the same timing and checkout evidence on installed 0.1.15. See [the implementation findings](move-conversation.md#implementation-findings) for the resulting settlement and adoption decisions.


A follow-up to the no-existing-checkout case at pushed HEAD `7729549b3d51980246cb5bb8bb533a05651187bf` compared the destination Git object inventory before and after the handoff. It gained one commit, zero trees and zero blobs. The new snapshot commit's parent was the already-present pushed HEAD and its tree ID exactly matched that parent's tree. This measures newly stored destination objects. The 0.1.14 source constructs the bundle using `--not --remotes=origin`, which excludes the already-pushed objects. The run did not inspect attachment bytes.

## Matching the installed release in isolation

Both cases also passed with the checksum-verified standalone T3 Code 0.1.15 release, protocol 2, on two temporary loopback servers. The destination preserved both original messages without a destination-side action. It created a named checkout when the branch was free and a detached checkout when an existing clean worktree held the branch. The existing checkout stayed at its original path and commit.

The absent-checkout case used pushed commit `624d2316d72e169f6840ca2cd98885489f05f9bb`. The existing-checkout case used `a5e23653d1ce0c82fe273caf70dfd941f6fd6725`. Each destination gained one snapshot commit, zero trees, and zero blobs. Each snapshot used the pushed tip as parent and had the same tree. This measures the destination Git object store after transfer. The wire bundle was not captured. [Official 0.1.15 asset and checksum](https://github.com/pingdotgg/t3code/releases/expanded_assets/v0.1.15)

The 0.1.15 server records an uncertain import before sending it and marks the source thread departed once the destination import succeeds. Ticketry must reconcile a known or uncertain departure before repeating the move. T3 Code may create a detached checkout even though both Macs already have the same pushed code. [Thread handoff source](https://github.com/pingdotgg/t3code/blob/v0.1.15/apps/server/src/peer/handoff/ThreadHandoff.ts) [Checkout selection source](https://github.com/pingdotgg/t3code/blob/v0.1.15/apps/server/src/peer/handoff/HandoffGit.ts)

### Rebinding the imported conversation to the tracked checkout

The `--move-track-existing` 0.1.15 fixture passed with pushed commit `bb6b497a7e3bdb27f433442f5dd9785d017c32b9`. The destination verified both the imported detached checkout and the tracked checkout at that commit. T3 Code then applied a conditional thread metadata update from the original detached path to the tracked path. The destination projection kept the same thread ID and both original messages. Git confirmed the tracked branch and commit remained clean. The temporary detached checkout was left intact until fixture cleanup.

The implementation can use the tracked checkout after validating it locally and confirming the same conversation has moved there. This check used synthetic messages and did not send a provider turn. Installed two-Mac proof is still pending.

The 0.1.15 handoff itself schedules a destination provider turn. The fixture disabled provider execution, so the preserved transcript and successful rebind do not establish which checkout or ticket tools that automatic turn would use. The supported Start RPC has no option to defer it until Ticketry finishes setup. The approved fallback starts the fresh chat through Ticketry's ordinary launch sequence. [T3 Start request](https://github.com/pingdotgg/t3code/blob/v0.1.15/packages/contracts/src/rpc.ts#L1048-L1058) [T3 destination import](https://github.com/pingdotgg/t3code/blob/v0.1.15/apps/server/src/orchestration-v2/ThreadImportService.ts#L231-L278)
