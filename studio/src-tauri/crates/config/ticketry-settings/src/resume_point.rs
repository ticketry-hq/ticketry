use std::collections::BTreeMap;

use sea_orm::{ConnectionTrait, EntityTrait};
use serde::Deserialize;

use crate::{
    board_people::preferences::{self, RESUME_POINT},
    entities::app_settings,
    SettingsPersistenceError,
};

pub(super) async fn identity(
    database: &impl ConnectionTrait,
) -> Result<(String, String), SettingsPersistenceError> {
    let (scope, key) = preferences::fixed_identity(database, "host", RESUME_POINT).await?;
    Ok((scope.as_str().to_owned(), key.as_str().to_owned()))
}

pub(super) async fn read(
    database: &impl ConnectionTrait,
) -> Result<Option<app_settings::Model>, SettingsPersistenceError> {
    Ok(app_settings::Entity::find_by_id(identity(database).await?)
        .one(database)
        .await?)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct ResumePoint {
    project_id: String,
    module_id: Option<String>,
    selected_ticket_by_module: BTreeMap<String, String>,
    active_tab_by_ticket: BTreeMap<String, Tab>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", deny_unknown_fields)]
enum Tab {
    #[serde(rename = "details")]
    Details,
    #[serde(rename = "doc")]
    Document {
        #[serde(rename = "relPath")]
        relative_path: String,
    },
    #[serde(rename = "terminal", alias = "chat")]
    Run {
        #[serde(rename = "agentRunId")]
        agent_run_id: String,
    },
}

pub(super) fn valid(value: &serde_json::Value) -> bool {
    let Ok(point) = serde_json::from_value::<ResumePoint>(value.clone()) else {
        return false;
    };
    valid_id(&point.project_id)
        && point.module_id.as_deref().is_none_or(valid_id)
        && point.selected_ticket_by_module.len() <= 100
        && point.active_tab_by_ticket.len() <= 100
        && point
            .selected_ticket_by_module
            .iter()
            .all(|(module, ticket)| valid_id(module) && valid_id(ticket))
        && point.active_tab_by_ticket.iter().all(|(ticket, tab)| {
            valid_id(ticket)
                && match tab {
                    Tab::Details => true,
                    Tab::Run { agent_run_id } => valid_id(agent_run_id),
                    Tab::Document { relative_path } => {
                        relative_path.len() <= 1024
                            && !relative_path.contains(['\\', '\0'])
                            && relative_path
                                .split('/')
                                .all(|component| !matches!(component, "" | "." | ".."))
                    }
                }
        })
}

fn valid_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}
