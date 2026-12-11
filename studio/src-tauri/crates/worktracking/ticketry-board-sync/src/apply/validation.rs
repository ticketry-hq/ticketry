//! Structural validation of a received change before anything is applied.

use sea_orm::DbErr;

use crate::{
    change::Change,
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
    let valid = !table.identity.is_empty()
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
        && row.len() == table.fields.len() + usize::from(ticket_tombstone)
        && (!ticket_tombstone || ticket_contents::valid(change))
        && row.iter().all(|(field, value)| {
            (ticket_tombstone && ticket_contents::is_key(field)) || table.valid_value(field, value)
        })
        && if table.is_link() {
            change.fields == [LINK_PRESENT]
        } else if !change.present {
            table.name == "worktracker_issue" && change.fields.is_empty()
        } else {
            !change.fields.is_empty()
                && change.fields.iter().all(|field| {
                    fields.insert(field) && table.mutable_fields().any(|allowed| allowed == field)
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
    use super::{validate, Change};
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
}
