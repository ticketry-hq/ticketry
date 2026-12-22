//! Refreshing the saved model rows from the providers themselves.
//!
//! Each activated provider is asked and saved on its own, so one that fails
//! keeps its last-known models while the others still update. A refresh writes
//! model rows only: activation, Codex profiles and the global default belong
//! to [`ProviderCatalogService::update`].

use sea_orm::{
    ColumnTrait, DatabaseConnection, DatabaseTransaction, DbErr, EntityTrait, QueryFilter,
    QueryOrder, QuerySelect, SqliteTransactionMode, TransactionOptions, TransactionTrait,
};
use seaography::CustomOutputType;
use ticketry_entities::{
    agent_model, agent_model_reasoning_level, launch_binding, provider, StringList,
};
use ticketry_provider::{
    provider_contract, CatalogCommand, CatalogRefreshPolicy, DiscoveredModel, Provider,
};

use super::provider_catalog_migrations::apply_model;
use super::{ProviderCatalog, ProviderCatalogError, ProviderCatalogService};

/// The models were replaced with the provider's current list.
const REFRESHED: &str = "refreshed";
/// The provider publishes no list, so its saved models are its catalog.
const UNAVAILABLE: &str = "unavailable";
/// The provider could not be read or saved. Its saved models are unchanged.
const FAILED: &str = "failed";

/// Runs a provider's catalog command. Execution owns how it is found and run.
#[async_trait::async_trait]
pub trait ProviderModelSource: Send + Sync {
    /// Return the command's output, or a sentence saying why there is none.
    async fn read(&self, provider: Provider, command: CatalogCommand) -> Result<Vec<u8>, String>;
}

/// What a refresh did for one activated provider.
#[derive(Clone, Debug, Eq, PartialEq, CustomOutputType)]
pub struct ProviderModelRefresh {
    pub provider: String,
    /// `refreshed`, `unavailable` or `failed`.
    pub status: String,
    /// Why a failed provider was not refreshed.
    pub detail: Option<String>,
    /// Models the provider no longer offers that a workflow launch still names.
    pub retained_models: StringList,
}

#[derive(Clone, Debug, Eq, PartialEq, CustomOutputType)]
pub struct ProviderModelsRefresh {
    /// One outcome per activated provider, ordered by provider slug.
    pub outcomes: Vec<ProviderModelRefresh>,
    pub catalog: ProviderCatalog,
}

impl ProviderCatalogService {
    pub async fn refresh_models(
        &self,
        source: &dyn ProviderModelSource,
    ) -> Result<ProviderModelsRefresh, ProviderCatalogError> {
        let activated = provider::Entity::find()
            .filter(provider::Column::Activated.eq(true))
            .order_by_asc(provider::Column::Slug)
            .all(self.database())
            .await?;
        let mut outcomes = Vec::with_capacity(activated.len());
        for row in activated {
            let Some(provider) = Provider::from_slug(&row.slug)
                .filter(|kind| provider_contract(*kind).metadata().settings_configurable)
            else {
                continue;
            };
            outcomes.push(refresh_provider(self.database(), source, provider, &row.id).await);
        }
        Ok(ProviderModelsRefresh {
            outcomes,
            catalog: self.load().await?,
        })
    }
}

async fn refresh_provider(
    database: &DatabaseConnection,
    source: &dyn ProviderModelSource,
    provider: Provider,
    provider_id: &str,
) -> ProviderModelRefresh {
    let outcome = |status: &str, detail, retained_models| ProviderModelRefresh {
        provider: provider.slug().to_owned(),
        status: status.to_owned(),
        detail,
        retained_models: StringList(retained_models),
    };
    let contract = provider_contract(provider);
    let command = match contract.refresh_policy() {
        CatalogRefreshPolicy::PersistedDatabase => return outcome(UNAVAILABLE, None, Vec::new()),
        CatalogRefreshPolicy::ProviderCommand(command) => command,
    };
    // The provider answers before the write lock is taken.
    let models = match source.read(provider, command).await {
        Ok(output) => contract
            .parse_model_catalog(&output)
            .map_err(|error| error.to_string()),
        Err(reason) => Err(reason),
    };
    let models = match models {
        Ok(models) => models,
        Err(reason) => return outcome(FAILED, Some(reason), Vec::new()),
    };
    match save_models(database, provider_id, &models, command.retained_models).await {
        Ok(retained) => outcome(REFRESHED, None, retained),
        Err(error) => outcome(
            FAILED,
            Some(format!("The new models could not be saved: {error}")),
            Vec::new(),
        ),
    }
}

/// Replace one provider's models in a single transaction, keeping the id of
/// every model that is still offered. Returns the models kept for a workflow.
async fn save_models(
    database: &DatabaseConnection,
    provider_id: &str,
    models: &[DiscoveredModel],
    shipped: &[&str],
) -> Result<Vec<String>, DbErr> {
    let transaction = database
        .begin_with_options(TransactionOptions {
            sqlite_transaction_mode: Some(SqliteTransactionMode::Immediate),
            ..TransactionOptions::default()
        })
        .await?;
    for model in models {
        let efforts = model.efforts.iter().map(String::as_str).collect::<Vec<_>>();
        apply_model(&transaction, provider_id, &model.name, &efforts).await?;
    }
    let kept = models
        .iter()
        .map(|model| model.name.as_str())
        .chain(shipped.iter().copied());
    let withdrawn = agent_model::Entity::find()
        .filter(agent_model::Column::ProviderId.eq(provider_id))
        .filter(agent_model::Column::Name.is_not_in(kept))
        .order_by_asc(agent_model::Column::Name)
        .all(&transaction)
        .await?;
    let mut retained = Vec::new();
    for model in withdrawn {
        if is_named_by_a_workflow(&transaction, &model.id).await? {
            retained.push(model.name);
            continue;
        }
        agent_model_reasoning_level::Entity::delete_many()
            .filter(agent_model_reasoning_level::Column::AgentModelId.eq(&model.id))
            .exec(&transaction)
            .await?;
        agent_model::Entity::delete_by_id(model.id)
            .exec(&transaction)
            .await?;
    }
    transaction.commit().await?;
    Ok(retained)
}

/// A launch binding points at its model by id, so that row cannot be deleted
/// without rewriting the user's workflow.
async fn is_named_by_a_workflow(
    transaction: &DatabaseTransaction,
    model_id: &str,
) -> Result<bool, DbErr> {
    Ok(launch_binding::Entity::find()
        .select_only()
        .column(launch_binding::Column::Id)
        .filter(launch_binding::Column::ModelId.eq(model_id))
        .into_tuple::<i64>()
        .one(transaction)
        .await?
        .is_some())
}
