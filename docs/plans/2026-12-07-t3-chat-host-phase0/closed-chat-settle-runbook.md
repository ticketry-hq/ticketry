# Settle chats closed before upgrading Ticketry

Run the [one-off tool](probes/closed-chat-settle.mjs) just before the upgrade.
It inventories closed T3 chat runs that have a thread ID. It opens the Runs
database read-only and reads the pinned T3 environment when one is supplied.
The report includes the run ID, thread ID, environment ID, title, and close
time. A title is null when the Runs row has no custom title and its T3
snapshot is unavailable.

## Review the inventory

Run from the repository root with Node 22+ and SQLite's `sqlite3` CLI. Use an
explicit path to the pre-upgrade Ticketry Runs `state.db` or a consistent
snapshot containing the latest closes. Keep the report and session JSON in
an owner-only directory. Set these variables for the loopback T3 sidecar.

- `T3_BASE` is its HTTP origin at `127.0.0.1`.
- `T3_SESSION_FILE` is the absolute path to the short-lived session JSON
  from `t3 auth session issue`. Issue it for the intended T3 home with
  `orchestration:read` for inventory and add `orchestration:operate` for send.
  The [Phase 0 capture instructions](settle-results.md#reproduce-the-capture)
  show the session command.
- `FRAMES_LOG` is an owner-only path for redacted RPC frames. Thread snapshot
  bodies are omitted.

```sh
umask 077
node docs/plans/2026-12-07-t3-chat-host-phase0/probes/closed-chat-settle.mjs \
  --database "$runs_db" > "$reviewed_inventory"
```

Without a T3 connection, the inventory still lists matching rows and marks
their environments disconnected. Run once per connected environment if the
database has rows from several. A matching environment must report the
version, orchestration protocol, and migration in `config/t3-pin.json`.

Review the entire list. Only `settle` rows are eligible to send. Already
settled, archived, deleted, missing, and disconnected threads are skipped.

## Send the reviewed inventory

With the intended T3 endpoint and a session that can operate, pass the
reviewed inventory explicitly to send.

```sh
node docs/plans/2026-12-07-t3-chat-host-phase0/probes/closed-chat-settle.mjs \
  --database "$runs_db" --send "$reviewed_inventory" > "$send_report"
```

The tool compares the current inventory with the reviewed file and allows a
previously eligible row to have become settled. It rechecks each distinct
eligible thread before sending one `thread.settle`, then reads it back.
The send report gives each refusal reason. Exit status 2 indicates a
refusal, skip after review, or unconfirmed request. An unconfirmed result
stops the batch. Inspect the report and refresh the inventory before sending
again. A thread already settled receives no further settle command. If more
chats closed between the inventory and upgrade, capture and review a fresh
inventory just before upgrading.

Historical settlement targets each directly mapped thread. The live close
policy for its side chats has no historical migration decision. This tool
sends no interruption and performs no side-chat traversal. If a thread
refuses because work is still active, resolve it in T3 and review a new
inventory. After upgrade Ticketry's watcher adopts settled threads in its
watched set.

## Verification

Create a synthetic database and run the offline inventory.

```sh
scratch_dir="$(mktemp -d)"
probe_dir=docs/plans/2026-12-07-t3-chat-host-phase0/probes
sqlite3 "$scratch_dir/state.db" < "$probe_dir/closed-chat-settle-fixture.sql"
env -u T3_BASE node "$probe_dir/closed-chat-settle.mjs" \
  --database "$scratch_dir/state.db"
```

The offline fixture returns four closed chats with thread IDs, all
disconnected. The terminal, ended but open chat, and chat without a thread
are absent. SHA-256 of the fixture database was unchanged.

In a disposable, digest-verified T3 0.1.14 home, the inventory distinguished
an unsettled thread, an already-settled one, an archived one, a missing
one, a running turn driven by an offline provider fixture, and two rows
with another or no environment ID. The send settled the idle thread and
reported the running thread's pending approval refusal. A second send
skipped the settled thread and reported the standing refusal. The fixture
database SHA-256 was unchanged across both sends.
