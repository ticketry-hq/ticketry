use std::time::{SystemTime, UNIX_EPOCH};

use sea_orm::{ActiveValue::Set, DatabaseTransaction, EntityTrait, IntoActiveModel};
use seaography::{
    async_graphql::{
        dynamic::{InputValue, ResolverContext, TypeRef},
        Error, ErrorExtensions,
    },
    Builder, OperationType,
};
use seaolim::{
    register_restricted_model_mutation, ModelWrite, PreparedModelWrite, RestrictedModelMutation,
    RestrictedMutationField, ViewSerializers,
};

use crate::{
    entities::app_settings,
    global_mcp_setup::{self, GlobalMcpSetupDecision, StoredDecision},
    schema::settings_error,
    SettingsPersistenceError,
};

const SAVE_FAILED: &str = "Global MCP setup could not be saved.";

struct UpdateGlobalMcpSetup;

#[sea_orm::prelude::async_trait::async_trait]
impl RestrictedModelMutation<app_settings::Entity, app_settings::ActiveModel>
    for UpdateGlobalMcpSetup
{
    async fn prepare(
        &self,
        ctx: &ResolverContext<'_>,
        transaction: &DatabaseTransaction,
    ) -> seaography::async_graphql::Result<
        PreparedModelWrite<app_settings::ActiveModel, app_settings::Model>,
    > {
        let decision = ctx.args.try_get("decision")?.string()?;
        let decision = GlobalMcpSetupDecision::parse(decision).ok_or_else(|| {
            Error::new("Global MCP setup must be accepted or skipped.")
                .extend_with(|_, extension| {
                    extension.set("code", "global_mcp_setup_setting_invalid")
                })
                .extend_with(|_, extension| extension.set("field", "decision"))
        })?;
        let encoded = serde_json::to_string(&StoredDecision { decision })
            .map_err(|error| settings_error(SettingsPersistenceError::from(error), SAVE_FAILED))?;
        let (scope, key) = global_mcp_setup::fixed_identity()
            .map_err(|error| settings_error(error, SAVE_FAILED))?;
        let existing =
            app_settings::Entity::find_by_id((scope.as_str().to_owned(), key.as_str().to_owned()))
                .one(transaction)
                .await
                .map_err(|error| {
                    settings_error(SettingsPersistenceError::from(error), SAVE_FAILED)
                })?;
        let updated_at = now();
        let write = match existing {
            Some(model) => {
                let mut active = model.into_active_model();
                active.value = Set(encoded);
                active.updated_at = Set(updated_at);
                ModelWrite::Update(active)
            }
            None => ModelWrite::Insert(app_settings::ActiveModel {
                scope: Set(scope.as_str().to_owned()),
                key: Set(key.as_str().to_owned()),
                value: Set(encoded),
                updated_at: Set(updated_at),
            }),
        };
        Ok(PreparedModelWrite::new(write, ()))
    }
}

pub(super) fn register(builder: &mut Builder) {
    register_restricted_model_mutation::<app_settings::Entity, app_settings::ActiveModel, _>(
        builder,
        RestrictedMutationField::new("update_global_mcp_setup_setting", OperationType::Update)
            .argument(InputValue::new(
                "decision",
                TypeRef::named_nn(TypeRef::STRING),
            )),
        UpdateGlobalMcpSetup,
        ViewSerializers::default(),
    );
}

fn now() -> String {
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("the system clock predates the Unix epoch");
    sea_orm::prelude::DateTimeUtc::from_timestamp(elapsed.as_secs() as i64, elapsed.subsec_nanos())
        .expect("the system clock is outside SQLite's datetime range")
        .to_rfc3339()
}
