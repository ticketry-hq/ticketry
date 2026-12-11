# Ticket history GraphQL contract

Seaography provides the generated history entity query, filtering, ordering and pagination. The Details operation binds the ticket ID and pages by occurrence time and entry identity.

| Generated operation | Public fields | Identity and scope | Invariant and decision |
| --- | --- | --- | --- |
| Create one | None | Committed ticket transition or board settlement | History derives from another committed fact in the same transaction. Keep private. |
| Create batch | None | Each entry has a concrete originating fact | A batch of caller-supplied facts could invent history and identities. Keep private. |
| Update | None | Immutable entry identity | An authored state move and a projected settlement's identity are immutable. Keep private. |
| Delete | None | Ticket ownership or a superseded settlement projection | The replica applier can retire a provisional settlement when it learns a later competing write. Keep private. |

Database constraints enforce keys, references and well-formed values. A Seaography hook only intercepts a submitted history write and cannot make it part of an independently committed transition or replicated settlement. The transition service appends immutable state moves within the transition transaction. The replica applier materializes settlements from the replicated authored journal in the apply transaction. It can retire an earlier projection when later changes arrive. A stale settlement row cannot circulate as an authored change or revive after replay. The SDL shape test guards the generated read and absence of all four writes. The board tracer splits one offline editing episode across frames and restarts a receiver between them.
