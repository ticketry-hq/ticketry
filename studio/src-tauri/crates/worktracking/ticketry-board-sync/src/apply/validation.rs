//! Structural validation of a received change before anything is applied.

use sea_orm::DbErr;

use crate::{
    change::{Change, DESTINATION_STATE_GROUP, STATE_GROUPS},
    classification::{Table, LINK_PRESENT, TABLES},
};

use super::ticket_contents;

pub(crate) fn validate(change: &Change) -> Result<&'static Table, DbErr> {
    let table = TABLES
        .get(change.table_name.as_str())
        .ok_or_else(|| DbErr::Custom("invalid board change (unclassified table)".into()))?;
    let invalid = || DbErr::Custom(format!("invalid board change ({})", table.name));
    let row = change.row.as_object().ok_or_else(invalid)?;
    let mut fields = std::collections::BTreeSet::new();
    let ticket_tombstone = table.name == "worktracker_issue" && !change.present;
    let destination_group = row.get(DESTINATION_STATE_GROUP);
    // Old journal envelopes and replay receipts keep their authored contents.
    // The peer's revision can validate as legacy metadata, never as a field write.
    let legacy_revision = table.name == "worktracker_issuetype"
        && row
            .get("workflow_revision")
            .is_some_and(|value| value.as_i64().is_some());
    // Pre-15 ticket envelopes have no tab order. Keep their original bytes
    // for replay, and never let an omitted value win a field stamp.
    let legacy_tabs = table.name == "worktracker_issue" && !row.contains_key("workspace_tab_order");
    let valid = !table.identity.is_empty()
        && (!legacy_tabs
            || !change
                .fields
                .iter()
                .any(|name| name == "workspace_tab_order"))
        && uuid::Uuid::parse_str(&change.change_id).is_ok()
        && !change.mac_id.is_empty()
        && change.mac_id.len() <= 128
        && change
            .author
            .as_ref()
            .is_none_or(crate::change::Author::valid)
        && change.sequence > 0
        && change.physical_ms >= 0
        && change.logical >= 0
        && change.logical < i64::MAX
        && change.seen.iter().all(|(actor, [physical, logical])| {
            !actor.is_empty()
                && actor.len() <= 128
                && *physical >= 0
                && (0..i64::MAX).contains(logical)
                && (*physical, *logical) < (change.physical_ms, change.logical)
        })
        && row.len() + usize::from(legacy_tabs)
            == table.fields.len()
                + usize::from(ticket_tombstone)
                + usize::from(destination_group.is_some())
                + usize::from(legacy_revision)
        && (!ticket_tombstone || ticket_contents::valid(change))
        && destination_group.is_none_or(|value| {
            change.destination_state_id().is_some()
                && value
                    .as_str()
                    .is_some_and(|group| STATE_GROUPS.contains(&group))
        })
        && row.iter().all(|(field, value)| {
            field == DESTINATION_STATE_GROUP
                || (ticket_tombstone && ticket_contents::is_key(field))
                || (legacy_revision && field == "workflow_revision")
                || table.valid_value(field, value)
        })
        && if table.is_link() {
            change.fields == [LINK_PRESENT]
        } else if !change.present {
            (ticket_tombstone || crate::identity::slot_columns(table.name).is_some())
                && change.fields.is_empty()
        } else {
            !change.fields.is_empty()
                && change.fields.iter().all(|field| {
                    fields.insert(field)
                        && (table.mutable_fields().any(|allowed| allowed == field)
                            || (legacy_revision && field == "workflow_revision"))
                })
        };
    if !valid {
        return Err(invalid());
    }
    let identity: Vec<_> = table
        .identity
        .iter()
        .map(|key| row[*key].as_str().ok_or_else(invalid))
        .collect::<Result<_, _>>()?;
    if !table.valid_identity(&identity, &change.row) || !table.valid_authorship(change) {
        return Err(invalid());
    }
    let expected = if identity.len() == 1 {
        identity[0].to_owned()
    } else {
        serde_json::json!(identity).to_string()
    };
    if expected != change.row_id {
        return Err(invalid());
    }
    Ok(table)
}

#[cfg(test)]
mod tests {
    use super::{validate, Change, DESTINATION_STATE_GROUP};
    use serde_json::json;

    #[test]
    fn received_rows_cannot_address_local_fields_or_mistype_board_values() {
        let id = uuid::Uuid::new_v4().simple().to_string();
        let mut change = Change {
            sequence: 1,
            change_id: uuid::Uuid::new_v4().simple().to_string(),
            mac_id: "fixture".into(),
            author: None,
            physical_ms: 100,
            logical: 0,
            table_name: "worktracker_modulepresentation".into(),
            row_id: id.clone(),
            present: true,
            seen: Default::default(),
            fields: vec!["rank".into()],
            row: json!({ "module_id": id, "rank": "V" }),
        };
        assert!(validate(&change).is_ok());

        change.row["tab_hidden"] = json!(1);
        assert!(validate(&change).is_err());
        change.row.as_object_mut().unwrap().remove("tab_hidden");
        change.fields.push("tab_hidden".into());
        assert!(validate(&change).is_err());
        change.fields.pop();
        change.row["rank"] = json!(1);
        assert!(validate(&change).is_err());
        change.row["rank"] = json!("V");
        change.table_name = "module_links".into();
        assert!(validate(&change).is_err());
    }

    #[test]
    fn destination_group_is_optional_and_valid_only_on_present_ticket_state_changes() {
        let id = uuid::Uuid::new_v4().simple().to_string();
        let state = uuid::Uuid::new_v4().simple().to_string();
        let mut change = Change {
            sequence: 1,
            change_id: uuid::Uuid::new_v4().simple().to_string(),
            mac_id: "fixture".into(),
            author: None,
            physical_ms: 100,
            logical: 0,
            table_name: "worktracker_issue".into(),
            row_id: id.clone(),
            present: true,
            seen: Default::default(),
            fields: vec!["state_id".into()],
            row: json!({
                "id": id, "name": "Ticket", "type": "task", "sequence_id": "DEV-1",
                "description": "", "created_at": "", "updated_at": "", "project_id": id,
                "state_id": state, "is_archived": 0, "rank": "V", "issue_type_id": id,
                "parent_id": null, "module_id": null, "sprint_id": null,
            }),
        };
        assert!(validate(&change).is_ok(), "older journal without metadata");
        for invalid in [json!(null), json!(true), json!("done")] {
            change.row[DESTINATION_STATE_GROUP] = invalid;
            assert!(validate(&change).is_err());
        }
        change.row[DESTINATION_STATE_GROUP] = json!("completed");
        assert!(validate(&change).is_ok());
        change.row["state_id"] = json!(null);
        assert!(validate(&change).is_err());
        change.row["state_id"] = json!(state);
        change.fields = vec!["name".into()];
        assert!(validate(&change).is_err());
        change.fields = vec!["state_id".into(), DESTINATION_STATE_GROUP.into()];
        assert!(validate(&change).is_err());
    }
}
