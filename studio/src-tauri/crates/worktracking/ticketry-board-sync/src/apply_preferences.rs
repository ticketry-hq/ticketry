//! Tell Studio that authoritative settings changed after replication. Keys
//! describe the domains to read again. No preference values enter the feed.

use std::collections::{BTreeMap, BTreeSet};

use sea_orm::{DbErr, EntityTrait, QuerySelect};
use serde_json::json;
use ticketry_entities::project;
use ticketry_runs::{NewStatusEvent, StatusEventRepository};

use crate::{apply::ApplyPermit, change::Change};

#[derive(Default)]
pub(crate) struct Changes<'a> {
    people: BTreeMap<&'a str, BTreeSet<&'static str>>,
    catalog: bool,
}

impl<'a> Changes<'a> {
    pub(crate) fn record(&mut self, change: &'a Change) {
        match change.table_name.as_str() {
            "worktracker_provider"
            | "worktracker_agentmodel"
            | "worktracker_reasoninglevel"
            | "worktracker_agentmodelreasoninglevel" => self.catalog = true,
            "app_settings" => {
                let key = match change.row["key"].as_str() {
                    Some("keybindings") => "keybindings",
                    Some("instant_launch") => "instant_launch",
                    Some("launch_choices") => "launch_choices",
                    Some("provider_activation" | "global_launch_default") => "provider_catalog",
                    _ => return,
                };
                if let Some(person) = change.row["scope"]
                    .as_str()
                    .and_then(|scope| scope.strip_prefix("person:"))
                {
                    self.people.entry(person).or_default().insert(key);
                }
            }
            _ => {}
        }
    }

    pub(crate) async fn publish(
        mut self,
        permit: &ApplyPermit<'_>,
        events: &StatusEventRepository,
    ) -> Result<(), DbErr> {
        if self.people.is_empty() && !self.catalog {
            return Ok(());
        }
        let tx = permit.transaction();
        let mut keys = ticketry_settings::local_board_actor(tx)
            .await?
            .and_then(|actor| self.people.remove(actor.person_id.as_str()))
            .unwrap_or_default();
        if self.catalog {
            keys.insert("provider_catalog");
        }
        if keys.is_empty() {
            return Ok(());
        }
        let payload = json!({"keys": keys});
        let projects = project::Entity::find()
            .select_only()
            .column(project::Column::Id)
            .into_tuple::<String>()
            .all(tx)
            .await?;
        for project_id in projects {
            events
                .append(
                    tx,
                    NewStatusEvent {
                        event_id: &uuid::Uuid::new_v4().simple().to_string(),
                        project_id: &project_id,
                        event_kind: "board_preferences.changed",
                        payload_version: 1,
                        subject_kind: "board_preferences",
                        subject_id: &project_id,
                        agent_run_id: None,
                        automation_attempt_id: None,
                        work_item_id: None,
                        payload: &payload,
                    },
                )
                .await
                .map_err(|error| DbErr::Custom(error.to_string()))?;
        }
        Ok(())
    }
}
