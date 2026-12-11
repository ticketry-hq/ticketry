## Sprint Goal ordering

- Generated capability attempted: generated SprintGoal update and existing restricted SprintGoal update.
- Exact missing behavior: replace one open Sprint's complete goal order in one transaction, including goals whose positions remain unchanged.
- Client selection or aliases cannot validate the complete id set or reserve one stamp across all model writes.
- Column codecs, guards and entity filters restrict individual rows. They cannot require a complete ordered set or stamp the whole order.
- A database index and per-row lifecycle hooks cannot express one authored reorder across all rows. The position index allows ties because independently created goals may arrive at the same position.
- Create-one remains the existing restricted SprintGoal create. Create-batch remains private.
- Ordinary update remains text-only. Delete remains the existing restricted SprintGoal delete.
- The operation uses Seaolim's restricted model set, the same framework used by State reorder. It reuses the current open-sprint ownership check and goal revision update.
- The request can name one concrete Sprint and its ordered goal IDs. It can change positions only. The command ignores caller-supplied goal text, timestamps and parent links because those fields are absent from its input.
- The operation-registry and mutation surface checks guard the API. A two-board test changes the complete order on each board while apart, leaves a different stationary goal on each, and checks that every position comes from the later order.
- Registry field: reorder_sprint_goals. A whole-list reorder cannot be represented by independent model updates.
