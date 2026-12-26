## AppSetting keybinding update

- Generated capability attempted: generated create-one, create-batch, update, and delete for `app_settings`.
- Exact missing behavior: the public write is an upsert for exactly `scope = "host"` and `key = "keybindings"`. The caller may supply only a JSON value. Ticketry derives the composite identity and timestamp.
- Why `.graphql` selection/alias/adapter is insufficient: a client operation cannot remove generated identity fields or make the generated update filter bind one required row.
- Why `ColumnOptions`, skips, guards, or `entity_filter` are insufficient: skips can hide protected columns, but generated update still accepts an optional filter and can affect several rows. The write also materializes the fixed row when it does not exist.
- Why a database constraint/default and SeaORM lifecycle hooks are insufficient: the composite primary key prevents duplicate identities, but it cannot choose the one public identity, restrict the caller to the JSON value, or provide update-or-insert behavior through one generated mutation.
- Create-one safety: private. Generated create would let callers choose the setting identity and timestamp.
- Create-batch safety: private for the same reason and because keybinding settings are one fixed row.
- Update safety: private. Generated update exposes an optional many-row filter and does not materialize a missing fixed row.
- Delete safety: private. Keybinding settings have no public delete contract.
- Smallest custom seam: `update_keybinding_setting(value)` is a restricted model-shaped upsert returning the authoritative `AppSetting` row as `KeybindingSetting`.
- SeaORM transaction/domain module used: `RestrictedModelMutation::prepare` reads the fixed composite identity in Seaolim's transaction and prepares one `ActiveModel` insert or update. Seaolim owns persistence and commit.
- Protected fields excluded: `scope`, `key`, and `updated_at` are absent from the public mutation arguments. No generated `AppSetting` mutation is registered.
- Identity/scope binding: the view always binds `host/keybindings`; callers cannot submit or filter identity.
- Drift/regression test: the keybinding GraphQL tests assert the exact mutation SDL, absence of generated setting writes, fixed identity, JSON round-trip, unrelated-row preservation, restart readback, and typed storage failures.
- Registry entry, if this is genuinely non-CRUD: none. This remains a model-shaped update.

## AppSetting global MCP setup decision

- Generated capability attempted: generated create-one, create-batch, update and delete for `app_settings`.
- Exact missing behavior: one upsert binds `scope = "host"` and `key = "global_mcp_setup"`, accepts only `accepted` or `skipped`, and derives the JSON value and timestamp. A missing row means undecided.
- Why selection, aliases and adapters are insufficient: a client operation cannot bind the required composite identity or remove writable identity fields from the public contract.
- Why skips, guards, filters and column codecs are insufficient: generated update still permits a many-row optional filter and does not create the absent fixed row. A column codec cannot enforce one model identity or implement the upsert.
- Why constraints, defaults and hooks are insufficient: the composite primary key prevents duplicate rows but cannot supply one restricted public update-or-insert operation. Hooks do not replace the caller field allowlist.
- Generated write audit: create-one and create-batch remain private because callers would choose setting identities; update remains private because of its optional many-row filter and absent-row behavior; delete remains private because this decision has no public delete contract.
- Smallest custom seam: `update_global_mcp_setup_setting(decision)` uses `RestrictedModelMutation` and SeaORM to insert or update exactly `host/global_mcp_setup`, returning the authoritative `AppSetting` row. A read of this fixed identity reports the persisted setup decision; it does not expose a second settings store.
- Protected fields: the caller cannot submit scope, key, raw JSON or timestamp. Unknown decisions are rejected before writing; unrelated rows remain untouched.
- Drift/regression tests: `studio/src-tauri/tests/global_mcp_setup_settings_graphql.rs` checks the exact decision allowlist and mutation shape, accepted/skipped persistence and startup readback, undecided reads, and invalid-decision refusal. Desktop startup and installation tests verify accepted-only writes and development exclusion.
- Registry entry: none; this remains a model-shaped update.

## AppSetting launch choices

- Generated capability attempted: generated create-one, create-batch, update and delete for `app_settings`.
- Exact missing behavior: one Person's saved start choices (per ticket, per workflow stage, and starred models) live in the one fixed `launch_choices` preference. A write changes one entry of it and leaves the others as they are.
- Why selection, aliases and adapters are insufficient: a client operation cannot bind the composite identity, and sending the whole document back would lose an entry another window or Mac saved in between.
- Why skips, guards, filters and column codecs are insufficient: generated update permits a many-row optional filter, does not create the absent row and replaces the whole JSON value.
- Why constraints, defaults and hooks are insufficient: they cannot choose the identity or merge one entry into the stored value.
- Generated write audit: create-one, create-batch, update and delete stay private for the reasons given above for the other settings.
- Smallest custom seam: `update_launch_choice_setting(target, value)` uses `RestrictedModelMutation` to merge one entry. `target` is `ticket:<id>`, `stage:<issue type>:<state>` or `favorites`; a `null` or empty value removes the entry. It returns the authoritative row. `launch_choice_setting` reads it.
- Protected fields: the caller cannot submit scope, key or timestamp. Unknown targets, providers, hosts and fields are refused before writing.
- Scope: a personal preference. Board sync carries it between one Person's Macs and to nobody else.
- Drift/regression tests: `launch_choices_tests.rs` in `ticketry-settings` checks merging, removal, validation and resolution order; `tests/graphql_mutation_surface.rs` checks the exact SDL; `tests/board_sync_tracer/launch_choices.rs` checks which Macs receive it.
- Registry entry: none; this remains a model-shaped update.
