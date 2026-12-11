# Plan: reclaiming acknowledged tombstones and the rest of the board change log (CDN-3623)

**Basis.** Design 1 wins (two of three judges), with every fatal flaw the judges raised fixed and the listed grafts added. I re-read each reference below in the current tree. Nothing was built or run, and other agents are editing this area, so line numbers may drift.

**Path roots**
- `R` = `/Users/karthik/.config/ticketry-pocock/worktrees/ticketry-main/CODIN-3623-make-this-multi-device-ready`
- `C` = `R/studio/src-tauri/crates/worktracking/ticketry-board-sync/src`
- `W` = `R/studio/src-tauri/crates/worktracking/ticketry-work-management/src/work_management`
- `T` = `R/studio/src-tauri/tests`

**How the judges' fatal flaws against Design 1 are fixed**

| Flaw | Fix | Section |
|---|---|---|
| A joiner through a removed source that does not know it was removed can reach other Macs | Hello carries the join's provenance; a first-contact admission rule refuses it; the rule is re-checked inside `apply::batch` | §3.4 |
| No fail-stop after reclamation | A per-origin "reclaimed cut", checked after every duplicate check and shipped in the snapshot | §1 I5, §4.6 |
| The lapse is checked only at Hello, so it can race a batch | Admission, which includes the lapse, runs at the top of `apply::batch`, inside the IMMEDIATE transaction | §3.3 |

**What is kept unchanged**
- **The join pin in the floor.** `pin.snapshot_after` stays in the floor. This answers Judge 1's flaw against Design 3 (the fence did not cover the source's own stream).
- **The "no active member, reclaim nothing" guard** (`C/journal_retention.rs:117`). This answers Judge 2's flaw against Design 2.
- **Existing cursor semantics.** `received_through` and `drain_through` keep today's meaning. The three-Mac test stays byte-for-byte, and so does the `(11, 25)` unit test in `C/acknowledgement.rs:75-92`.

---

## 1. Invariants

**I0, closure per origin.** For each origin X, Mac M has applied every X change whose stamp is strictly below `board_sync_frontier_M[X]`.
- Today this holds because:
  - outgoing batches are prefixes of the sender's log (`C/change_log.rs:5-32`);
  - relays are logged again in arrival order (`C/apply.rs:227-231`);
  - the frontier moves only on applied changes and their `seen` (`C/apply.rs:232-241`);
  - snapshots carry rows, journal and frontier together (`C/snapshot.rs:106-129`).
- Order-group rows share one stamp (`C/order.rs:55-62`, `C/capture.rs:237-255`), and `apply` advances the frontier at the first row of a group. That is why every comparison against the frontier below is strictly `<`.

**I1, stability (what may be reclaimed).** M may delete journal row `c` only when all of these hold:
- (a) Every Mac that is a member, or can still become one through a live join offer, has applied `c`.
- (b) M already holds everything each of those Macs authored or relayed before it applied `c`.
- (c) `(stamp(c)) < frontier_M[origin(c)]`, strictly.
- (d) `c` is not a `board_mac_departures` envelope.
- (e) If `c` is a `present = 1` write on `worktracker_issue` or `board_design_file`, removing it leaves every settlement projection unchanged (§4.4).

Why (a) and (b) are enough:
- `ticket_delete::apply` (`C/apply/ticket_delete.rs:17-60`) and `before_edit` (`:64-113`) need journal rows only to judge changes that are concurrent with them. (a) and (b) rule such changes out.
- Field merging reads `board_sync_field_stamps`, not the journal.
- Snapshots carry rows (`snapshot_filter` returns `"1"` for every scope except Attachment and PersonPreferences, `C/classification.rs:92-110`).
- Nothing outside the crate reads `board_sync_changes`. I grepped every other crate.

**I2, the floor enforces (a) and (b).** Section 4.2 gives the formula. It is built from:
- the *retained bound* of each member, which is a fenced acknowledgement that is promoted only after M has drained that member's head;
- the departure barrier;
- live join pins.

**I3, the join fence.** While Mac Q holds a live offer for joiner J, Q's settled acknowledgement to any peer M is at most Q's cursor on M when the offer was taken (0 if Q had no cursor on M then).
- Any row of M's log at or below that cursor reached J, either in J's snapshot journal or below J's snapshot frontier.
- The fence lifts when the pin is released (J enrolled and acknowledged), lapses, or J departs. Q's next settled value comes with Q's head, which already contains J's `board_macs` row. M therefore learns J before it uses the raised bound.

**I4, the departure barrier.** A departed Mac R keeps its frozen retained bound in M's floor until every active member's retained bound is at or beyond `d_R`. `d_R` is the position in M's log of the first departure envelope targeting R. Departure envelopes are never reclaimed, so `d_R` always exists.
- Once the barrier passes, every active member has received the departure, and M has drained each of them past that point.
- Every edit of R that a member accepted before learning of the removal is therefore already at M.
- Afterwards members refuse R (`C/membership.rs:8-19`).

**I5, fail-stop.** `board_sync_reclaimed_cut[O]` is the highest stamp M has reclaimed for origin O.
- An arriving change `c` that passed every duplicate check, with `c.seen[O] < cut[O]` for some `O ≠ c.mac_id` (a missing key counts as `[0,0]`), contradicts I1. M refuses the batch with an error. It never applies such a change.
- Without this check, `classified_write::write` inserts the full `row_json` when the row is missing (`C/apply/classified_write.rs:100-101`), which would silently bring a deleted ticket back.

**I6, joining confined to the source.** A Mac that installed a join snapshot syncs only with its source until the source has acknowledged the joiner's own `board_macs` journal row.
- This makes lapse safe: a lapsed joiner's data can only leave through a source that refuses it.
- Admission (§3.4) closes the case of a removed source.

---

## 2. Data and migrations

**Bookkeeping for every new table or column**
- Install it with `CREATE TABLE IF NOT EXISTS`, plus an `ALTER TABLE … ADD COLUMN` guarded by `pragma_table_info`, in the owner's `install`, reached from `C/schema.rs:91-94`.
- Add a per-Mac line to `C/classification.txt`, or extend the existing lines at :38-46.
- Add the table to `BOARD_BOUND` in `C/apply/snapshot_install.rs:145-191`.

### Changed tables

| Table | Change |
|---|---|
| `board_sync_peer_acks` | Add `pending_settled`, `pending_drain` and `retained_bound`, each `INTEGER NOT NULL DEFAULT 0`. A default of 0 means nothing is reclaimed until a settled acknowledgement is promoted, which is conservative. |
| `board_sync_join_pins` | Add `offer_generation TEXT NOT NULL DEFAULT ''`, `offered_ms INTEGER NOT NULL DEFAULT 0` and `lapsed INTEGER NOT NULL DEFAULT 0`. The upgrade backfills `offered_ms` from `clock::WALL_MILLIS` and the generation with a fresh UUID. |
| `board_sync_changes` | Drop index `board_sync_reclamation_successor` (`C/journal_retention.rs:45-48`). Add index `board_sync_changes_departure_target ON board_sync_changes(json_extract(row_json,'$.target_mac_id')) WHERE table_name='board_mac_departures'`. |
| `board_sync_replay_receipts` | Read-only from phase 3 on. No new rows are written. It stays bounded (at most 32,768 rows) and keeps travelling in snapshots. |

### New per-Mac tables

| Table | Purpose |
|---|---|
| `board_sync_join_fences(joiner_id, peer_id, received_through, PRIMARY KEY(joiner_id, peer_id))` | Written only when a pin row is new, copied from `board_sync_peers`. Deleted on release, or when the pin is replaced after a lapse. |
| `board_sync_join_enrollment(singleton PK CHECK(singleton=1), source_mac, offer_generation, enrollment_sequence NULL, completed INT DEFAULT 0, lapsed INT DEFAULT 0)` | Joiner side. Written by snapshot restore and kept after completion, because it is the provenance the joiner sends in Hello. |
| `board_sync_reclaimed_cut(mac_id PK, physical_ms, logical)` | I5. Raised only in the compaction transaction. Travels in the snapshot. |
| `board_sync_retention_scan(singleton PK CHECK(singleton=1), after_sequence)` | Scan position. Without it, held rows would starve the scan window. |
| `board_sync_settled_history(entry_id PK)` | Phase 6 only. Travels in the snapshot. |

### Wire format: enrollment preview 13, complete reclamation 14 (`C/session.rs`)

The phase-1 enrollment build used protocol 13. The completed reclamation build uses protocol 14 so intermediate builds cannot exchange changes or snapshots with it. Mixed Macs pause under the existing “sync paused: update Ticketry on …” rule.

With matching migration ledgers, a phase-1 build would otherwise accept a compacted phase-5 snapshot and later apply a relayed tombstone whose change ID has neither a journal entry nor a receipt. That replay could delete a ticket the Board had kept. The Hello and snapshot version checks now reject this combination before applying data.

| Message | New field | Rule |
|---|---|---|
| `Acknowledgement` (`C/acknowledgement.rs:6-13`) | `settled_through: i64` | Session validation adds `0 ≤ settled_through ≤ received_through` |
| `Hello` (`C/session.rs:18-28`) | `joined_through: Option<JoinProvenance { source_mac, offer_generation }>`, `join_lapsed: bool` | — |
| `JoinSnapshot` (`C/snapshot.rs:17-30`) | `offer_generation: String` | Must be a UUID |
| `JoinSnapshot` | `reclaimed_cut: BTreeMap<String, [i64;2]>` | Each entry must be strictly below the snapshot frontier for its origin |

Phase 6 adds `JoinSnapshot.settled_history: Vec<String>` (sorted, unique, 32-hex ids). If phase 6 ships separately, it advances the protocol again.

**Upgrade of a populated journal.** No rewrite is needed. Retained bounds start at 0, the backlog drains at up to 256 deletes per sync round once bounds rise, and legacy receipts keep working. The file does not shrink, because nothing in the crates sets `auto_vacuum`, but growth stops.

---

## 3. Join fence and its interaction with removal

### 3.1 The settled acknowledgement (source side, `C/acknowledgement.rs`)

`observe` stays one SELECT, so the settled value and the head are consistent:
```
received_through = COALESCE(board_sync_peers[peer], 0)                      -- unchanged
drain_through    = sqlite_sequence head                                      -- unchanged
settled_through  = MIN(received_through,
                       MIN over pins p WHERE p.lapsed = 0 AND p.peer_id <> :peer
                                     AND NOT has_departed(p.peer_id):
                           COALESCE(fence(p.peer_id, :peer).received_through, 0))
```

`remember` keeps today's statement unchanged (`:53-60`) and adds a second statement for the pending pair. A new pair is taken only after the previous one has been promoted, so a peer that writes constantly cannot starve promotion:
```
UPDATE board_sync_peer_acks SET pending_settled = :settled, pending_drain = :drain
 WHERE peer_id = :peer AND pending_settled <= retained_bound AND :settled > retained_bound
```

`promote(tx, peer)` is new:
```
retained_bound = pending_settled
  WHERE pending_settled > retained_bound
    AND pending_drain <= board_sync_peers[peer].received_through
```
It runs every round, including on an idle link, so a pin release with no new changes still reaches M.

### 3.2 Pins, generations and lapse (`C/join_pin.rs`)

- **`reserve`** (`:16-45`):
  - If no pin exists, insert the pin with a new `offer_generation` (UUID v4) and `offered_ms`, and insert the fence rows `(joiner, peer, received_through)` from `board_sync_peers`.
  - If a live pin exists, keep the earliest pin and its generation; a retry may send a newer snapshot with the same generation, which is safe because a later snapshot contains the earlier one.
  - If a lapsed pin exists and the joiner is not in `board_macs`, delete it and its fences and insert a fresh pin with a new generation.
  - `reserve` returns the generation, and `snapshot_for_join_in` (`C/snapshot.rs:73`) puts it in the snapshot.
- **`release_if_enrolled`** (`:47-60`): unchanged condition. It also deletes the pin's fence rows.
- **`lapse_expired(tx)`**, new:
  - `UPDATE … SET lapsed = 1 WHERE lapsed = 0 AND offered_ms + 7 days < WALL_MILLIS AND peer_id NOT IN board_macs`.
  - It runs after the batch's changes are applied. A joiner whose `board_macs` row arrived in this batch therefore never lapses.
- **`offer_state(peer)`** returns one of `Live(generation)`, `Lapsed` or `None`.

### 3.3 Joiner side (`C/join_enrollment.rs`, new)

- **`record`** is called from `snapshot_install::restore` after `clear_old_board`. It stores `source_mac` and `offer_generation`.
- **`require_route(local, peer)`** runs at the top of `synchronize_inner`, before Hello. If enrollment is not completed and `peer ≠ source`, it fails with "Finish joining through <source name> first".
- **`complete_if_acknowledged(tx, peer, ack)`** runs in `apply::batch`:
  - If `peer = source`, first fill `enrollment_sequence` lazily: `MIN(sequence)` of local `board_macs` changes with `row_id = local`.
  - Then set `completed = 1` when `ack.received_through ≥ enrollment_sequence`.
  - Because acknowledgements are observed before the batch (`C/session.rs:166`), completion happens on the second round with the source.
- **`mark_lapsed`** runs in its own short transaction when the source's Hello says `join_lapsed`. The session then fails with "This join expired. Join the board again."
- **`pub async fn board_join_lapsed(db) -> bool`** is exported from `C/lib.rs`.
- **After a lapse**, a new `W/board_join_expiry.rs` exposes `leave_after_lapsed_join(db)`. If the join lapsed and the local Mac has not departed, it calls `leave_board` (`W/board_membership.rs:12-20`).
  - It is called from `R/studio/src-tauri/crates/execution/ticketry-workspace-runtime/src/board_session.rs` (`synchronize_board_workspace`, :41-66) when the sync returns an error.
  - Then `prepare_board_join_identity` (`W/board_join_identity.rs`) issues a fresh identity, because the current one has departed, and `verify_join_identity` and `replace_departed_identity_in` (:53-101) handle the re-join.
  - The leave envelope never leaves this Mac, because of I6 and the source's refusal.

### 3.4 Admission (`C/join_admission.rs`, new)

`admit(conn, local, peer, provenance) -> Result<()>` applies only when `peer ∉ board_macs` and the peer sent provenance. Legacy joiners and harness `joined_from` boards send none and are admitted as today. It refuses in two cases:

1. **Expired join.** `provenance.source_mac == local`, and `offer_state(peer)` is not `Live(g)` with `g == provenance.offer_generation`. The error is `JoinExpired`. Before sending Hello, the source sets `Hello.join_lapsed` from the same check, using the authenticated `peer_mac_id`.
2. **Removed source.** `provenance.source_mac ≠ local` and `has_departed(provenance.source_mac)`. The error is "This Mac joined through a removed Mac. Join again through a current Board Mac."
   - When the source is simply unknown here, admission is safe: until this Mac learns the source, its floor is capped by the fence of whichever member introduced the source.

**Called in two places:**
- In `C/session.rs` after the Hello identity check (:117).
- At the top of `apply::batch`, beside `require_active` (`C/apply.rs:79`), inside the IMMEDIATE transaction, before any change is applied. `batch` gains the `provenance: Option<&JoinProvenance>` parameter, passed from `C/session.rs:188`.

This in-batch check closes both races:
- a pin lapsed by a concurrent session after this session's Hello;
- a departure of the source that a concurrent session committed after this session's Hello.

### 3.5 How removal interacts with the fence

- A removed source P that does not yet know it was removed can still complete J. J then dials others:
  - Macs that know P departed refuse J (rule 2).
  - A Mac Q that does not know yet admits J. Q logs J's rows before it receives the departure, and M's barrier for P waits until Q's bound passes `d_P`. By then M has drained Q past J's `board_macs` row, so J is a member at M with bound 0.
- A pin whose joiner has departed stops fencing (§3.1) and is ignored in the floor, as today (`C/journal_retention.rs:114-116`). The barrier for J takes over.
- Nothing changes in the Remove and Leave commands (`W/board_membership.rs`) or in the departure foreign key (`R/studio/src-tauri/crates/config/ticketry-settings/src/board_people/membership.rs:10-13`).

---

## 4. Compaction algorithm and trigger

### 4.1 Trigger and order inside `apply::batch` (`C/apply.rs:56-149`)

Everything runs in the one IMMEDIATE transaction. A crash commits all of it or none of it, and every stored value only rises, so retries are safe.

1. `require_active` (existing), then `join_admission::admit`.
2. Apply the changes; each change runs the admission chain in §4.6.
3. Refresh history and the other projections (existing, :121-128).
4. `acknowledgement::remember`.
5. `join_pin::release_if_enrolled`.
6. `join_enrollment::complete_if_acknowledged`.
7. **Cursor update.** If the batch is non-empty, behave as today. If it is empty, set `board_sync_peers[peer] = MAX(cursor, requested.drain_through)`.
   - This is safe because the peer reads its outgoing batch after its own `observe` (`C/session.rs:166-175`), and `fit_batch` always sends at least one row when one exists (:226-240). So no row exists in `(cursor, drain_through]`.
   - It replaces the "stream checkpoint": AUTOINCREMENT already keeps the head across deleted rows.
8. `acknowledgement::promote(peer)`.
9. `join_pin::lapse_expired`.
10. `journal_retention::compact(tx, local)`. It is skipped when the local Mac has departed.

### 4.2 The floor (`C/journal_retention/floor.rs`)

```
members  = (board_macs.id ∪ board_sync_peers.peer_id ∪ board_sync_peer_acks.peer_id)
           − {local} − departed − {ids with a lapsed pin that are not in board_macs}
active_bound(Q) = COALESCE(acks[Q].retained_bound, 0)            for Q ∈ members
barrier(R) for departed R:
           d_R = MIN(sequence) of departure envelopes targeting R  (head if none, conservatively)
           pending iff MIN(active_bound) < d_R  →  contributes COALESCE(acks[R].retained_bound, 0)
pins     = snapshot_after of pins with lapsed = 0 whose joiner has not departed
floor    = MIN(active bounds, pending barriers, pins)
           nothing is reclaimed if members is empty (today's guard) or floor = 0
```

Peers that have synced but have no `board_macs` row count as members. That covers harness boards and introduced Macs that sync before their membership row arrives (`R/studio/src-tauri/crates/app/ticketry-desktop/src/desktop/board_sync_runtime/connections.rs:93-94`).

### 4.3 The scan (`C/journal_retention.rs`, root)

- **Candidates.** Up to 512 per round, in sequence order, where:
  - `sequence > scan_after` and `sequence ≤ floor`;
  - `table_name <> 'board_mac_departures'`;
  - `(physical_ms, logical) < board_sync_frontier[mac_id]`.
- **Delete budget:** 256 per round.
- **Scan position.** Store the last scanned sequence. Wrap `scan_after` to 0 when fewer than 512 rows came back.
- **What each candidate gets:**
  - `worktracker_issue` or `board_design_file` with `present = 1` go through the §4.4 check, cached per row for the round. If the ticket row is absent from `worktracker_issue`, the write is deleted directly, because `refresh_settlements` skips missing issues (`C/history.rs:69-77`).
  - Every other candidate is deleted directly. That covers ticket tombstones with their `_retained` payload, link tombstones, owned rows, presence, preferences and catalogue rows.
- **Each delete:**
  - raises `board_sync_reclaimed_cut[mac_id]` to the row's stamp if it is higher;
  - writes no replay receipt;
  - the 32,768 stop (`:14, 126-139`) is removed.

### 4.4 Ticket and design-file writes (`C/journal_retention/history_inputs.rs`)

A write is reclaimable only if, for every field it carries, every other retained `present = 1` envelope on the same row carrying that field is causally comparable with it under `Write::knows` (`C/history/settlements.rs:27-30`). That makes it a singleton episode.

**Why this leaves the projection unchanged:**
- The write's episode yields no entries.
- Every later write already knows it.
- Removing it can only weaken the `observed` shortcut in `episodes()` (:90-109), and it never changes which writes join an episode.

`load_writes` (:147-177) becomes `pub(crate)` over `&impl ConnectionTrait`, and so do `Write` and `knows`. Writes in real concurrent episodes stay until phase 6.

### 4.5 Field stamps (phase 5, `C/journal_retention/field_stamps.rs`)

For each `(table_name, row_id)` reclaimed this round, delete its `board_sync_field_stamps` rows when both hold:
- the row is absent from its table;
- no envelope for it remains.

A late write to such a row can only be concurrent with the reclaimed delete, and I5 stops it.

### 4.6 Admission of each change in `apply` (replaces `C/apply.rs:160-173`)

The chain lives in `C/journal_retention/replay.rs`, renamed from the current receipt code:
1. A legacy receipt match means a duplicate. The hash check stays (`:76-94`).
2. A `change_id` already in the journal means a duplicate.
3. `(physical, logical) < frontier[change.mac_id]`, strictly, means a duplicate. Strict `<` keeps the rest of a split order group applicable.
4. Fail-stop (I5): for each `(O, cut)` with `O ≠ change.mac_id`, if `change.seen[O] < cut`, return `Err("A board change arrived that this Mac already released (from <mac>). Sync stopped to protect deleted work.")`.

The fail-stop does not fire for a fenced joiner. Every row M reclaimed is, by I1(a), held by the pending joiner, so the joiner's snapshot frontier, and with it the `seen` of every write it captures, is at least that row's stamp. Legacy holes from today's settings reclamation are not in the cut, which starts empty, so they cannot wedge a link.

### 4.7 Phase 6: conflict-episode freezing (last phase)

- A new file `C/history/settled_entries.rs` holds the contention groups and freezes their entry ids into `board_sync_settled_history` before the group's writes are deleted.
- `replace_projection` (`C/history.rs:84-116`) skips settled ids.
- The snapshot ships and validates them.

### 4.8 Observability

`C/journal_status.rs` (new) exports `pub async fn board_journal_status(db) -> BoardJournalStatus`:

| Field | Meaning |
|---|---|
| `held_changes` | rows still in the journal |
| `held_tombstones` | ticket tombstones still held |
| `waiting_on: Vec<JournalWait { mac_id, reason }>` | `reason` is one of `NotAcknowledged`, `Draining`, `PendingJoin { joiner }`, `Departing` |
| `join: Option<JoinProgress { source_mac, completed, lapsed }>` | the local Mac's own join |

Tests read this instead of SQL, which meets spec :393.

---

## 5. Ordered file-by-file changes

### Phase 1: fence, promotion, empty-batch cursor, enrollment, lapse, admission, status (PROTOCOL 13)

1. `C/acknowledgement.rs`: the field, column upgrade, fenced `observe`, the second `remember` statement, `promote`, unit tests.
2. `C/join_pin.rs`: columns, fences table, generation, replace-on-lapse, `lapse_expired`, `offer_state`, fence deletion on release.
3. `C/join_enrollment.rs` (new, about 130 lines).
4. `C/join_admission.rs` (new, about 80 lines).
5. `C/session.rs`:
   - `PROTOCOL = 13`;
   - the `Hello` fields;
   - `require_route` before Hello;
   - `admit` after :117;
   - `join_lapsed` handling;
   - settled validation at :168-172;
   - pass provenance to `batch`.
6. `C/apply.rs`: the §4.1 order, admission at :79, the empty-batch cursor at :132-141, promote and lapse before `compact`.
7. `C/snapshot.rs`: `offer_generation` and `reclaimed_cut`.
8. `C/apply/snapshot_install.rs`:
   - validate the generation and that the cut is strictly below the frontier (in `validate`, :12-113);
   - `join_enrollment::record` and restoring the cut (in `restore`, :115-140);
   - extend `BOARD_BOUND`.
9. `C/journal_retention.rs`: the floor uses `retained_bound` and the §4.2 member set. Scope is still the four tables.
10. `C/journal_status.rs` (new).
11. `C/schema.rs`: install calls at :91-94.
12. `C/classification.txt`: per-Mac lines.
13. `C/lib.rs`:
    - add `mod join_enrollment; mod join_admission; mod journal_status;`;
    - `pub use journal_status::{board_journal_status, BoardJournalStatus, JournalWait, JournalWaitReason, JoinProgress}`;
    - `pub use join_enrollment::board_join_lapsed`.
14. `T/fixtures/public-api.txt` (:101-120) and `T/fixtures/public-api-evidence.txt` (:100-): the new exports.
15. `W/board_join_expiry.rs` (new), plus its export in the work-management crate root, next to `leave_board`.
16. `R/studio/src-tauri/crates/execution/ticketry-workspace-runtime/src/board_session.rs`: call `leave_after_lapsed_join` when sync fails.

### Phase 2: departure barrier

17. `C/journal_retention/floor.rs` (new; take the floor out of the root file): the barrier, plus the departure-target index in `install`.

### Phase 3: frontier deduplication and fail-stop

18. `C/journal_retention/replay.rs` (new; the receipt code moves here): `admit_change`, the cut check, no new receipts.
19. `C/journal_retention.rs`: remove the receipt cap, add the scan position table, drop the successor index.
20. `C/apply.rs`: replace :160-173 with `journal_retention::admit_change`.

### Phase 4: tombstones and all other tables

21. `C/journal_retention.rs`: widen the candidate predicate as in §4.3, keeping departure envelopes.

### Phase 5: ticket and design-file writes, field stamps

22. `C/history/settlements.rs`: make `Write`, `knows` and `load_writes` `pub(crate)`, generic over `ConnectionTrait`.
23. `C/journal_retention/history_inputs.rs` (new).
24. `C/journal_retention/field_stamps.rs` (new).

### Phase 6: conflict-episode freezing (next protocol if released separately)

25. `C/history/settled_entries.rs` (new).
26. `C/history.rs`: `replace_projection` skips settled ids.
27. `C/snapshot.rs` and `C/apply/snapshot_install.rs`: `settled_history`.

### UI ticket (separate)

28. Settings and footer copy for:
    - "Finish joining through X";
    - "This join expired. Join the board again.";
    - "Sync stopped to protect deleted work";
    - "History kept for <Mac>".

    This work lives in the app tier and Studio `features/board-sharing/`. Per your rules it loads the interaction-design skill first, with Opus helpers.

### Follow-ups, not in scope

- **Transitive receipt points** for chain topologies (D–P–Q with no D–Q link). If adopted, the fence must also cap the source's own origin entry.
- **Retiring legacy receipts.** Every receipted change had a later same-author envelope, so each is already strictly below its author's frontier. Dropping them is safe only after phase 3 ships, and it departs from the judges' "retire once the cut covers the upgrade frontier" graft.

---

## 6. Tests

### Commands

These come from the manifests and from `docs/feature-map/board-sharing.md:59`. I have not run them.

**Pocock (default):**
```
PATH=/opt/homebrew/bin:$PATH cargo test --manifest-path studio/src-tauri/Cargo.toml --no-default-features --test board_sync_tracer <name>
```

**Core:** add `--features edition-core`. This is equivalent to `--features ticketry-edition/edition-core`, because the root package depends on `ticketry-edition`, `Cargo.toml:41,61`.

**Crate unit tests:**
```
cargo test --manifest-path studio/src-tauri/Cargo.toml -p ticketry-board-sync
```
The board-sync crate has no `ticketry-edition` dependency, so there is no separate core run for it. `-p ticketry-board-sync --features ticketry-edition/edition-core` would not resolve.

### Harness

- **New files**, each declared with `#[path]` in `T/board_sync_tracer.rs` next to :292:
  - `T/board_sync_tracer/tombstone_retention.rs`
  - `T/board_sync_tracer/join_fence.rs`
  - `T/board_sync_tracer/departure_barrier.rs`
  - `T/board_sync_tracer/ticket_write_retention.rs`
- **Product joins only.** Use `join::join` (`T/board_sync_tracer/join.rs:26`) or `prepare_board_join_offer` + `attempt_join` (:63), plus `activate_board_sharing`.
  - Boards made with `joined_from` + `install_sync` and no `board_macs` rows reclaim nothing, because the guard is kept.
- **Helpers to make `pub(super)`** in `T/board_sync_tracer/ticket_delete.rs`: `delete` (:73), `read` (:86), `tags` (:207), `add_tag` (:232).
- **Clock:** `BoardBackend::set_clock_millis` (`T/common/board_backend/mod.rs:150`).
- **Assertions** use public GraphQL and `board_journal_status`.

### Existing tests

| Test | What happens to it |
|---|---|
| `ticket_delete::a_drained_peer_can_still_have_an_unseen_join_that_needs_the_tombstone` (`:126-204`) | Unchanged. From phase 4 it is the fence's regression test: without the fence, D reclaims T, and the `["existing","unseen"]` assertion fails or the sync errors. |
| `journal_retention::reclaims_superseded_payloads_only_after_each_peer_and_pending_join_catch_up` (`T/board_sync_tracer/journal_retention.rs:48`) | Replace the `has_replay_receipt` assertions with `board_journal_status().held_changes` deltas. Keep the final "relayed copy is not re-inserted" check (:180-193). Add two `sync(&source, &late)` rounds after `join(&source, &late)` (:169) and before `sync(&lagging, &late)`, because of the enrollment gate. The `history_input` assertion (:156-166) becomes a status check in phase 5. This is the only one of the 13 join call sites that syncs a joiner with a non-source first. |
| `journal_retention::a_failed_join_offer_rolls_back_the_number_grant_and_snapshot_pin` (:13) | Add `board_sync_join_fences` to its residue SQL. |
| Unit `reclaims_before_the_slowest_drained_peer_and_join_pin` (`C/journal_retention.rs:255`) | Move to `floor.rs`. The departed-peer case becomes "frozen until the barrier passes". The `worktracker_issue`-row-kept case becomes "departure envelope kept". |
| Unit `exact_replay_ignores_forwarding_sequence_and_rejects_modified_body` (`:342`) | Moves to `replay.rs` unchanged. |

### New tracer tests

Each fails on today's code, and each also fails if the mechanism named in the last column is removed.

| Test | Scenario | Assertion that fails without the change |
|---|---|---|
| `tombstone_retention::an_acknowledged_tombstone_is_released_on_both_macs` | D activates and P joins. D deletes. Sync until stable. Restart D. | `held_tombstones == 0` on D and P, and the ticket stays gone after the restart. Fails today because tombstones are never reclaimed. |
| `tombstone_retention::the_tombstone_waits_for_a_late_joiner_then_goes` | The three-Mac sequence, continued with J↔P twice and then J↔D. | Before J↔D, D's `waiting_on` contains `PendingJoin{J}` via P, or J at bound 0. After J↔D, `held_tombstones == 0`, and labels and history are equal on all three. Fails without the fence. |
| `join_fence::a_released_join_fence_reaches_the_deleting_mac_on_an_idle_link` | As above, but D writes nothing after J enrolls. | D's `held_tombstones` reaches 0 with only empty batches. Fails if `remember` ignores a rise in the settled value alone, or if promotion runs only on non-empty batches. |
| `tombstone_retention::a_reader_of_a_reclaimed_tail_still_drains_its_peer` | P's tail is reclaimed, then a fresh joiner reads P from cursor 0 and P stays idle. | The joiner's `waiting_on` loses `Draining{P}`, and it reclaims. Fails without the empty-batch cursor rule. |
| `tombstone_retention::a_relayed_copy_of_a_reclaimed_delete_cannot_remove_a_kept_ticket` | D deletes while E edits concurrently, so the ticket is kept. Both are reclaimed on D. A lagging member L still holds T in its log, because L waits on a Mac that never acknowledges it directly. Late K joins through D (two rounds), then syncs L from cursor 0. | The ticket is readable on K and K's history equals D's. Fails without frontier deduplication, because `ticket_delete::apply` deletes the kept ticket. |
| `reorder::an_order_group_split_across_batches_is_applied_completely` | Reorder more than 128 rows in one order group, then sync. | All positions are equal on both Macs. Fails if deduplication uses `<=`. |
| `tombstone_retention::an_idle_pair_writes_nothing_to_the_journal` | 20 empty rounds. | `held_changes` is unchanged on both Macs. |
| `tombstone_retention::restart_mid_backlog_keeps_progress` | 600 deletes, one round, restart, then drain. | No ticket comes back, and `held_tombstones` reaches 0. |
| `departure_barrier::a_removed_macs_late_relay_still_meets_the_tombstone` | D, Q and R are members. D deletes; D↔Q until Q's bound covers T. R, offline with pre-delete state, adds a label and syncs only with Q, after Q has 130 local edits queued. D removes R. Run one D↔Q round, which stops before R's edit, then more rounds. | Sync succeeds, and D's tags equal `["existing","late"]` with a `delete` "kept" history line equal to Q's. Without the barrier D reclaims T in the first round, and the next round hits the fail-stop. |
| `departure_barrier::a_mac_that_joined_through_a_removed_mac_is_refused` | P offers to J. D removes P before P hears of it. J installs and completes with P, then dials D. | The sync is refused with the "joined through a removed Mac" error, and D's board is unchanged. Fails without admission rule 2. |
| `join_fence::an_abandoned_join_offer_lapses_and_reclamation_resumes` | P offers to J, which never installs. D deletes. `set_clock_millis` on P moves it 8 days ahead, then D↔P. | D's `held_tombstones` reaches 0. Fails without lapse. |
| `join_fence::a_lapsed_joiner_is_refused_and_a_new_offer_works` | J installs the offer, P lapses, then J↔P. A re-offer follows, using the same prepared identity. | The sync errors with the join-expired error and J's `join.lapsed` is true. After leaving and re-joining with the fresh offer, J converges. Fails without the generation check (the stale install would be admitted) or without replace-on-lapse (the re-offer would be refused). |
| `join_fence::a_new_mac_finishes_joining_through_its_source_first` | J joins through P, then J↔Q, then J↔P twice, then J↔Q again. | The first J↔Q fails with "Finish joining through"; the last one succeeds. Fails without the gate. |
| `ticket_write_retention::superseded_ticket_edits_are_reclaimed_without_changing_history` | 50 sequential title edits, then sync until stable. | `held_changes` drops, and GraphQL history is unchanged on both Macs. |
| `ticket_write_retention::a_conflict_episode_keeps_its_writes_and_history` | Concurrent title edits, then sequential ones, then a late joiner. | History is equal on all Macs and the late joiner, including after a further edit. Fails with naive class B, because `replace_projection` deletes the line. |
| `ticket_write_retention::a_settled_conflict_keeps_its_history_after_its_edits_are_reclaimed` (phase 6) | The conflict writes are reclaimed, then a later edit and a fresh joiner. | The settlement line survives. Fails without the settled-history table or the snapshot field. |

### New unit tests (crate)

| File | Tests |
|---|---|
| `acknowledgement.rs` | `remember` takes a new pending pair only after promotion; `promote` is monotonic and waits for the drain; `observe` gives 0 for a pin with no fence row and ignores the joiner's own pin |
| `join_pin.rs` | lapse leaves pins of enrolled joiners alone; replace-on-lapse issues a new generation and drops the fences |
| `join_admission.rs` | `batch_refuses_a_lapsed_joiner_after_hello`: `apply::batch` with a lapsed pin returns `Err` and applies no row. This is the race fix. |
| `replay.rs` | a change at the same stamp as the frontier is applied (split order group); the cut check skips the change's own origin, treats a missing `seen` key as 0, and runs only after the duplicate checks |
| `history_inputs.rs` | the projection is unchanged when singleton-episode writes are removed, over randomised histories |
| `floor.rs` | barrier freeze and pass; peers without `board_macs` count as members |

---

## 7. Feature-map and doc updates (in the same change)

**`R/docs/feature-map/board-sharing.md` Gotchas** (currently :94-110). Rewrite three paragraphs:
- :96: replace "Acknowledged Person preferences … Ticket tombstones and History inputs stay in the journal." Describe:
  - the settled acknowledgement and the drain promotion;
  - that any stable row can be reclaimed except departure envelopes and ticket writes in open conflict episodes;
  - frontier deduplication;
  - the fail-stop;
  - that receipts are read-only.
- :108-110: describe the join fence and its generation, the 7-day lapse, joining through the source first, admission of joiners whose source was removed, the departure barrier, and the empty-batch cursor. Delete the "explicit stream checkpoint" sentence.

**Elsewhere in the same file**
- :106: change "until it can preserve the equivalent causal episode information" to the singleton-episode rule, and from phase 6 the settled-history rule.
- :59 and the End-to-end table: list the four new tracer modules.

**Spec** `R/spec/ticket3--71007798/T3623--make-this-multi-device-ready/spec.md`
- :263: after "kept until every Board Mac has acknowledged it", add "and every pending join has completed or expired (seven days)".
- :299: change "tombstones stop waiting for it" to "tombstones stop waiting for it once every remaining Mac has learned of the removal".
- :258 needs no change.

**`docs/feature-map/README.md`**: update it if board-sharing's entry lists verification files.

---

## 8. Open questions for you

1. **Joining rules.** Is a 7-day join-offer lapse acceptable, along with confining a new Mac to its source until the source confirms it? A Mac offline longer than that after installing must join again. It keeps its backup, but edits made since it joined stay local.
2. **Fail-stop behaviour.** When a change contradicts something already reclaimed, should sync stop the link with a visible error (this plan), or skip that change and record a history line?
3. **The status read and Settings.** Is a public status read used by tests enough for spec :393, or must "History kept for <Mac>" also ship in Settings in the same Story?
4. **Indirect-only boards.** A board where two Macs only ever reach each other through a relay reclaims nothing until Remove. Is that acceptable, or do transitive receipt points move into scope?
## 9. Decisions (the person, December 11)

1. **Scope:** build phases 1 to 5 now, inside CDN-3623, with an independent check after each phase. The on-screen wording ("Finish joining through X", "This join expired. Join the board again.", "Sync stopped to protect deleted work", "History kept for <Mac>") is a separate UI ticket.
2. **Joining rule:** accepted as planned. A new Mac syncs only with its source until the source confirms it, and an unfinished join lapses after 7 days.
3. **Fail-stop:** stop sync with that Mac and show a visible error. Never skip the change.
4. **Relay-only boards:** accepted for now. They reclaim nothing until Remove, and transitive receipt points stay a follow-up.
