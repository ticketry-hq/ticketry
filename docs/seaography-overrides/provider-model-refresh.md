## Provider-model refresh

- Generated capability attempted: generated create, update and delete for `worktracker_agentmodel` and `worktracker_agentmodelreasoninglevel`, and the existing `update_provider_catalog`.
- Exact missing behavior: read each activated provider's current model list from its installed command, then replace that provider's rows as one unit and report what happened per provider. The caller supplies nothing; the server decides the rows.
- Why `.graphql` selection, aliases and adapters are insufficient: the rows come from a local command that the frontend cannot run, and a client that sent them would be choosing the provider catalog.
- Why skips, guards, filters and `update_provider_catalog` are insufficient: generated writes change caller-named rows. `update_provider_catalog` saves the user's choices (activation, profiles, default) in one transaction, so it can neither ask a provider nor let one provider fail while another applies.
- Why constraints, defaults and SeaORM hooks are insufficient: they act on a write already in progress and cannot start one from an external answer.
- Generated write audit: create, update and delete for both tables stay private. Models are changed only by catalog migrations and this refresh.
- Smallest custom seam: `refresh_provider_models` takes no arguments and returns one outcome per activated provider (`refreshed`, `unavailable` or `failed`) with the authoritative catalog. `ProviderCatalogService::refresh_models` asks through `ProviderModelSource`, reuses the migrations' `apply_model`, and commits each provider separately.
- Protected fields: activation, unattended support, Codex profiles, the global default and workflow launch bindings are never written. A withdrawn model that a launch binding names is kept, because deleting it would mean rewriting the workflow.
- Which providers can be asked: `CatalogRefreshPolicy` in the provider contract. `PersistedDatabase` providers are reported as `unavailable` and never asked.
- Drift/regression tests: `ticketry-settings/tests/provider_model_refresh.rs` covers replacement, rollback, per-provider failure, retained models and the untouched settings; `studio/e2e/graphql-mutation-surface.spec.ts` and `bun run --cwd studio graphql:drift` keep the mutation surface equal to the registry.
- Registry entry: `PROVIDER_CATALOG_OPERATION_EXCEPTIONS` in `studio/scripts/graphql-product-contract.mjs`.
