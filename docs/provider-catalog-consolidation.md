# Provider catalog consolidation

The refactor at 7f2732e6 replaces seven catalog-specific installers and their exported identity/ledger constants with three crate-root exports: `ProviderCatalogMigration`, `provider_catalog_migrations`, and `install_provider_catalog_migration`. Descriptors expose read-only identity, ledger and step; the settings crate owns registry contents and transaction runners. Implementation modules remain private.

Installation composes catalog descriptors with non-catalog migrations in historical step order, validates duplicate step numbers before any writes, and retains sprint execution step 0064 and sprint rank step 0065 from current main. Classification obtains catalog ledgers from the same validated registry. Existing ledger provenance, missing-provider behavior and repeated-install safety remain covered by historical compatibility and migration-chain tests.

The public API fixture deliberately removes the old per-catalog names and approves the three replacements; its structural evidence must be regenerated and checked after the reviewed names match. Test databases are temporary. This consolidation never opens or upgrades live Ticketry data.

Non-catalog descriptors and their exhaustive runner match are explicit Rust declarations. This avoids introducing an unmodeled item macro into the strict public API source inventory; migration-chain tests pin their exact historical ordering and identities.
