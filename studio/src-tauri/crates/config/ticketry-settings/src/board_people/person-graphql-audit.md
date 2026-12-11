# Person GraphQL contract

The Person entity exposes its generated read graph. Person identity and name are board data. They establish authorship and identify the preferences a Mac should use.

| Generated operation | Public fields | Identity and scope | Decision |
| --- | --- | --- | --- |
| Create one | None | Board setup or join | Creating a Person as part of a Mac association uses the association transaction. |
| Create batch | None | No batch caller | Keep private. |
| Update | Name | Required concrete Person identity | Keep raw update private and use the restricted Person model write. |
| Delete | None | Histories and preferences can outlive a Mac | Keep private. |

Seaography's generated update accepts optional filters, which permits a bulk write. The restricted Seaolim update binds one ID, validates the trimmed name, and returns the authoritative generated Person model. Local Board Mac association chooses the identity that labels authored changes and partitions preferences. Changing a Person's name uses the same contract from any Board Mac.

The Board Mac entity has generated reads. A raw create or update could associate an installation other than the one whose operator is making the assignment. The application derives the local Mac identity from its board clock and creates or updates the association in the share or join transaction. Removal belongs to board membership handling, so raw Board Mac batch and delete operations are private as well.

The GraphQL mutation surface test checks the exact restricted rename and confirms that neither model exposes raw writes. The Board sharing tracer renames a Person from a Mac belonging to a different Person and observes the committed name on its peer.
