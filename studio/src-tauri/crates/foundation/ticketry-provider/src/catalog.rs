#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CatalogRefreshPolicy {
    /// The provider publishes no model list to read. Its saved rows are the
    /// only catalog, and they change through the versioned registry alone.
    PersistedDatabase,
    /// The provider's own command prints the models it offers right now.
    ProviderCommand(CatalogCommand),
}

/// The read-only command that prints a provider's current models.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CatalogCommand {
    pub args: &'static [&'static str],
    /// Models Ticketry ships that this command never lists. A refresh keeps
    /// them, because the registry entry that added them never runs again.
    pub retained_models: &'static [&'static str],
}

/// One model a provider reported, with its reasoning levels in order.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DiscoveredModel {
    pub name: String,
    pub efforts: Vec<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ModelDefinition {
    pub name: &'static str,
    pub efforts: &'static [&'static str],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InstallationCatalog {
    pub active_by_default: bool,
    pub models: &'static [ModelDefinition],
    pub default_model: Option<&'static str>,
    pub default_effort: Option<&'static str>,
}

pub(crate) fn efforts_for(
    catalog: &'static InstallationCatalog,
    model: &str,
) -> Option<&'static [&'static str]> {
    catalog
        .models
        .iter()
        .find(|candidate| candidate.name == model)
        .map(|candidate| candidate.efforts)
}
