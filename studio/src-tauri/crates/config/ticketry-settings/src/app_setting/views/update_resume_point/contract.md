# Resume point model write

The persisted model is the existing AppSettings row. Its key is `resume_point` and its scope comes from the Mac's assigned Person. Unshared installations use their existing local host scope.

| Generated operation | Caller fields | Scope | Decision |
| --- | --- | --- | --- |
| Create one | None | One fixed Person and preference key | Use the identity-bound write that inserts when the row is absent. |
| Create batch | None | No batch caller | Keep private. |
| Update | Navigation value | One fixed Person and preference key | Keep filter-based generated updates private. |
| Delete | None | No delete caller | Keep private. |

The existing bound Settings read and Seaolim model write return the generated AppSettings shape. A general filter or raw primary-key input would let a caller target another Person or write unrelated settings. The restricted write accepts the four navigation fields, bounds maps, and rejects pane layout. The GraphQL mutation surface guards the public argument list and the board tracer checks cross-Mac convergence and Person isolation.
