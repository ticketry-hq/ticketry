# CDN-3675 ticket number storage proposal

Status: implementation in verification. Before this change the sequence field
was a GraphQL `Int`, the entity stored an `i32`, and JavaScript sorted by subtraction. These
contracts are sufficient for ordinary numbers. An infinite progression needs
arbitrary precision in storage, on the wire and when resolving a ticket key.
Widening to `i64` or a JavaScript number merely moves the exhaustion point.

Use an exact decimal string as the canonical ticket number in the work-item
model and generated GraphQL field. The existing restricted create operation
still assigns it and the update operation still excludes it. A migration
copies every existing number to its decimal spelling, maintains uniqueness
per project and keeps issued keys unchanged. Change ticket-key parsing and
producing sites to carry decimal strings without rounding. The persisted value prefixes the decimal digits with their length. Database sorting
uses that one field and the generated read/filter codec exposes the original decimal.
Studio compares exact values without converting the string to a JavaScript number.
The ordinary counter can remain an integer because its shared allocation is
below 100,000. Keep the pre-sharing allocator for a board that has never been
shared. Preserve historical ordinary keys already at or above the threshold
and start that board's first overflow progression above them.

## Ownership

- Exactly one Mac holds each project's ungranted ordinary tail. It issues
  disjoint inclusive grants of up to 200 remaining ordinary numbers. Grant
  delivery is repeatable by grant identity. The donor commits removal of its
  authority and the grant record in one transaction before the recipient may
  allocate from it. The recipient's issue insert and cursor advance also
  commit together. A Mac requests a refill at half used, even if it is using
  numbers while another request is pending. Sending, receiving and retrying a
  refill belongs to the board protocol. The local allocation path can proceed
  during a disconnected or delayed refill.
- The first sharing Mac owns the entire initial overflow arithmetic
  progression with step one. To grant a new Mac its own slot, the donor moves
  the split point past every number it ever issued in that progression, in
  any project. Beginning at that split point, the donor takes its even terms
  and the joining Mac takes its odd terms, both with twice the stride.
  The donor no longer allocates from its old progression after the split is
  committed. Already assigned numbers and previous grants remain reserved.
  All future terms stay above the threshold and each progression remains
  infinite. This works with simultaneous joins at independent donors because
  their prior progressions were disjoint. The exact next and step are decimal
  strings. Per-project cursors let a Mac use its own sequence in each project.
- Received overflow numbers never advance the ordinary counter or any local
  issuance cursor. Ordinary ranges and overflow ownership transfer only
  through explicit ownership facts. Generic field merge cannot independently
  manufacture authority on a second Mac. Local cursors and the installation's
  opted-in identity remain local. Reserve ownership facts belong to the
  board, and are deferred from generic LWW transport until join and refill can
  apply them as indivisible grants.

## Departure (CDN-3678)

Remove records the lost Mac's departure and leaves its allocation records
under their existing owner. Its ordinary grants, any ordinary remainder it
still owns, and its overflow band are retired for the shared board. A Mac can
issue keys while disconnected, so the remover's copy cannot certify which
numbers went unused. The surviving Macs allocate from their own ranges,
remainders and overflow bands, even when only one Mac remains. This preserves
existing keys and accepts gaps without blocking offline creation.

On connected Leave the departing Mac uses its local issuance cursors to certify
unused ordinary range suffixes and any unassigned ordinary remainder it owns.
It persists the receipt, transfers that authority and records its departure in
one transaction. First delivery requires the authenticated donor and the named
recipient to be active in the recipient's membership view. The recipient
applies the transfer and records the receipt atomically. An exact replay can
recover a lost acknowledgement after departure. The donor's issued prefixes
and overflow band stay out of the transfer. The departing copy becomes an
independent board with its own ordinary high-water mark and overflow fallback.

## Reuse and validation

The existing [work-item create transaction](../../../studio/src-tauri/crates/worktracking/ticketry-work-management/src/work_management/commands/work_items/create.rs)
already owns sequence allocation and is shared by GraphQL and MCP. The
[WorkItem operation](../../../studio/src/features/work-items/operations/workItems.graphql)
should use the generated model field and its generated filter for exact lookup.
The new behavior is the allocator's ownership, grant split and transactional
advance. No new product CRUD route is required.

Creation remains restricted, Update excludes ticket number, generated reads
return it and Delete keeps its existing model contract. The two-board API
fixture can grant a reserve by the same ownership service before the join
transport is delivered, then create work items in a partition and converge
them. Focused tests need to cover reserve consumption, refill idempotency,
ordinary counter isolation, overflow above machine integers and joins from
different already-partitioned donors.

The test exchange delivers reserve requests and replies after the authenticated
board batch. Each request retains its identity through a lost reply. A bounded
round rotates across projects that need a reserve. The installed board link
still needs to call this exchange. The allocator can assign numbers while
both Macs are apart.


## Replication startup and SQL boundary

Initialize the local board clock independently of replication. A sharing Mac
installs capture only when it owns an overflow band for that exact Mac
identity. Before bringing a copied receiver online, the pairing harness
claims the original board once, commits a grant from its authority, then
applies the grant on the receiver. The product join must apply that grant
before exposing the destination board to local commands. If active capture
has no matching authority, creation reports an invalid board and the old
counter stays idle. Public sync exchanges require the same authority and
active capture. The fixture checks that capture cannot start on an ungranted
copy.

The allocation tables hold private state behind WorkItem create and the
ownership grant operations. SQL advances cursors and assigns ranges in
the same reserved command transaction. SQLite bounds the ordinary ranges,
and exact decimal text stores unbounded progressions. Generic CRUD cannot
encode the ownership, replay and cursor invariants. The two-board public
WorkItem mutation test checks disjoint issuance and exact readback across a
partition. Grant writes use the same immediate command transaction as
WorkItem writes.

The one-time legacy migration bulk-encodes integer rows before SQLite
rebuilds the column. TicketNumber owns runtime parsing and storage encoding,
and the generated Seaography column uses it for exact filters and readback.
Adoption and preflight identify ordinary numbers from the digits after the
delimiter. The migration and adoption fixtures cover the conversion.


New projects originate on a single Board Mac with a fresh project UUID. If
a later catalog policy equates independently created projects that share a
slug, it must first resolve number authority for that namespace. Both Macs
could have already allocated ordinary numbers in their distinct local
projects. The sync startup guard does not resolve that catalog identity
case. Keep issued keys stable when choosing the catalog policy.
