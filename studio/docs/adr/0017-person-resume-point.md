# ADR 0017 · A Person’s Resume point

The Apollo client store owns the navigation being rendered. A Resume point may initialize that navigation from a choice the same Person made on another Mac. This amends [one holding per thing](../../../docs/decisions/2026-08-06-one-holding-per-thing.md).

The Resume point is one AppSettings row keyed by Person. The existing board merge chooses the last authored row. The row holds project, module, selected ticket per module, and active tab per ticket. Tabs use a run identity or a relative document path. A Mac without board sharing keeps its Resume point locally. The Preferences service derives the owning scope from the installation.

The navigation adapter reads the row at startup and when the window becomes active. It hands an accepted choice to the existing project, workspace and target restoration paths. A local navigation that begins while a read is in flight takes precedence. Received rows do not move a background window. Pane sizes, local folders and renderer state stay in their existing local holdings.

| Window state | Behavior |
| --- | --- |
| Opening an active window | Restore its saved navigation before the workspace appears. |
| Active with local navigation | Save the selection through the Person’s Settings row. |
| Background | Keep the current workspace visible in place and defer adoption. |
| Returning to the foreground | Read the current row and apply it if a local choice has not superseded the read. |
| Target unavailable | Use the existing project, module or Details fallback. |
| Read or write temporarily unavailable | Keep local navigation usable and recover on a later activation or edit. |
