---
name: machine-sync
description: Bring this checkout to the same code as the owner's other machine, in both directions, through the git remote. Use when asked to sync machines, "get the same version" on another Mac, pull what the other machine has, or send this machine's work in progress to the other one.
---

# Sync two machines to the same code

Code travels only through the git remote. Each machine runs one script; when
both have run it, both hold the same commit.

```bash
scripts/machine-sync.sh            # checkpoint, receive, send
scripts/machine-sync.sh --dry-run  # report only
```

One run commits every uncommitted change as a `wip: sync checkpoint`, merges
what the remote branch has, and pushes. It never rebases, resets, stashes or
force-pushes, so it is safe while other agents are editing the same checkout.

## The order

Sync the machine that has the newer work first, then the machine that needs it.

1. **Other machine.** You cannot run commands there directly. Call
   `t3_environment_links` for its `environmentId`, then `t3_project_list` with
   that id and pick the project whose repository matches this one. Start a
   `delegate_task` on that environment and project with a brief that says only:
   run `scripts/machine-sync.sh` from the repository root, start no subagents,
   change nothing else, and return the script's output and exit code verbatim.
2. **This machine.** Run `scripts/machine-sync.sh` here.
3. If this machine also sent commits (the output shows `sent: N` above zero),
   run step 1 once more so the other machine receives them.

## Reading the result

| Output | Meaning | What to do |
| --- | --- | --- |
| exit 0 | In sync with the remote branch. | Follow the `changed:` line below. |
| exit 2, `CONFLICT` | Both machines changed the same lines. The merge was aborted; nothing was pushed; the local checkpoint commit remains. | Stop and tell the person which files. Resolve only if they ask. |
| exit 3 | Refused: a new file looks like a secret or is over 5 MB, or the checkout is detached or mid-merge. | Report the message. Do not work around it. |

The `changed:` line says what the received commits need on this machine:

- `install`: run `bun install`.
- `rebuild`: Rust or native code changed. Restart `bun run desktop:dev`; a
  running app keeps the old binary.
- `frontend`: a running dev app picks it up through Vite; no action.

## Git-ignored design files

`spec/` is git-ignored. Files already force-added stay tracked and sync by
themselves. To publish new files in one design directory, name it:

```bash
scripts/machine-sync.sh --include spec/<project>/<ticket-directory>
```

The repository is public. Skim a directory for tokens, pairing links and
private addresses before including it for the first time.

## What does not sync

The board database, provider sign-ins and anything else outside the repository
stay on each machine.
