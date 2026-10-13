# Local agents, cloud checks, and dots

Research snapshot: 2026-10-12. Primary sources: official OpenAI documentation.
Scope: a personal pilot where local agents write most code and Codex Cloud
runs builds/tests and may make any small fix needed to get checks passing.
The requested workflow hands off automatically whenever the local agent needs
build/test results and applies returned fixes locally automatically. Reliable
source identity and conflict handling remain unresolved technical questions.

## Finding

**The docs describe delegation, but no end-to-end execution path has been
demonstrated.** Treating the dot's own computer as an interchangeable heavy-build
worker is not established by these sources. A real build/test round trip is
needed before choosing the architecture.

## User-reported execution blocker

On 2026-10-12 the user clarified that Codex CLI cannot currently run on their
dot's computer. Treat that route as unavailable. This is a user-reported
observation, not an independently reproduced failure; no failing command or
error output has been captured here.

This observation does not establish whether the dot can run build/test tools
directly, or whether its built-in delegation to a prepared Codex Cloud task
works for this account. Those are separate, unverified candidates. Neither
candidate should be treated as the selected architecture yet.

## Documented roles

| Component | Supported role | Boundary |
| --- | --- | --- |
| Dot's cloud computer | Persistent files, software, browser sessions, research and software work while personal devices are off. | These docs provide no CPU, memory, disk or heavy-build performance guarantee. [Computers and apps](https://learn.chatgpt.com/docs/dots/computers-and-apps#use-the-cloud-computer) |
| Dot coordinator | Create a cloud coding task in an already configured Codex Cloud environment; inspect results and send follow-up instructions to tasks it created. | A task stays on its original computer/environment. A new task has its own conversation and receives selected instructions/context. [Tasks and memory](https://learn.chatgpt.com/docs/dots/tasks-and-memory#assigned-work) |
| Codex Cloud environment | Published repository/dependency/tool setup with an isolated workspace per new task. Existing tasks retain their own files and installed tools; repository refresh preserves dependency caches. | Saved state is not source control. [Cloud environments](https://learn.chatgpt.com/docs/environments/cloud-environments#reuse-and-update-saved-state) |
| Connected personal computer | Local files, code, apps and local Codex tasks are available to the dot. | Only one personal computer can be connected; it must be online with ChatGPT open. This permission is separate from Codex connectivity and Work Sync. [Computers and apps](https://learn.chatgpt.com/docs/dots/computers-and-apps#connect-your-computer) |

## Subscription and usage

Dots are gradually rolling out to Pro 100/200/500 users over 18 outside the
EEA, UK and Switzerland; Business Premium worldwide; and Enterprise worldwide
with admin enablement. Eligibility does not guarantee immediate access.
Plus is not listed. Dot conversations do not count toward ChatGPT usage
limits, but delegated Work/Codex tasks count toward those products' limits.
[Dots access](https://learn.chatgpt.com/docs/dots#access)

Work and Codex share usage, including local messages and cloud chats. Cloud
tasks can consume more allowance than local messages, and weekly limits may
apply. Current allowance/reset times must be checked in the account's usage
dashboard; there is no documented unlimited build allowance here.
[Pricing](https://learn.chatgpt.com/docs/pricing#what-are-the-usage-limits-for-my-plan)

## Source handoff and results

The **IDE extension's cloud delegation** explicitly carries the existing chat
context, plan and local source changes into a new cloud chat. Its documented
return workflow is reviewing the cloud diff, iterating, and pulling changes
locally or creating a PR. This is client-specific evidence; it does not prove
the dot automatically transfers every dirty local worktree to a cloud task.
[Prompting: IDE to Cloud](https://learn.chatgpt.com/docs/prompting#cloud-delegation-ide--cloud)

The CLI separately documents experimental `codex cloud exec --env ENV_ID`
task submission and stable `codex apply TASK_ID` to apply a cloud diff locally.
Application uses `git apply` and exits nonzero on conflicts. The command
reference does not establish automatic local-source upload during submission.
[CLI reference](https://learn.chatgpt.com/docs/cli/reference#codex-cloud),
[Apply reference](https://learn.chatgpt.com/docs/cli/reference#codex-apply)

## Worker limits and open questions

Codex Cloud's default Pro worker has 4 vCPUs, 16 GiB RAM and 32 GiB disk; Plus
has 2 vCPUs, 8 GiB RAM and 8 GiB disk. Saved task VM state is recoverable for
up to seven days after the last turn/resume. Computer/browser-use tools are
unsupported; repository skills are available, but personal local skills are
not synced. [Cloud specifications and limitations](https://learn.chatgpt.com/docs/environments/cloud-environments#vm-specifications)

The pilot must establish:

1. Account availability and the exact local-source handoff the selected client
   supports, including untracked files, deletions and concurrent local edits.
2. Whether the actual Rust/frontend/browser workloads fit the worker's RAM,
   disk and runtime, and whether repeat checks benefit from warm caches.
3. Whether browser tests run through their own test runner despite the absence
   of computer/browser-use tools, and which native desktop checks stay local.
4. Whether the dot reliably notices completion, sends bounded repair follow-ups
   and returns logs, exit status, reports and the intended patch.
5. Source identity, cancellation, retry and conflict behavior so a result can
   be tied to the precise checkpoint tested.

These are proposed measurements, not documented guarantees. This research
did not verify account access, configure a cloud environment, run a workload,
publish changes or evaluate contractual permission for a customer-facing
service. It also did not establish unattended source synchronization or
automatic application of returned edits.
