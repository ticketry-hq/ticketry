use sea_orm::{ConnectionTrait, DbBackend, DbErr, Statement};

use crate::{change::Change, workspace_remote::board_repository_address};

const WORKTREE: &str = "board_worktree_presence";
const FOLDER: &str = "board_module_folder_presence";

/// The Mac that may publish local workspace observations once capture exists.
pub async fn captured_workspace_owner(db: &impl ConnectionTrait) -> Result<Option<String>, DbErr> {
    let installed = db
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT 1 FROM sqlite_schema
             WHERE type='trigger' AND name='board_sync_worktracker_issue_INSERT'",
        ))
        .await?
        .is_some();
    if !installed {
        return Ok(None);
    }
    let mac = ticketry_settings::local_board_mac_id(db)
        .await?
        .ok_or_else(|| DbErr::Custom("Board workspace presence lacks a local owner".into()))?;
    crate::number_authority::require(db, &mac).await?;
    Ok(Some(mac))
}

pub(crate) fn is_workspace_fact(change: &Change) -> bool {
    matches!(change.table_name.as_str(), WORKTREE | FOLDER)
}

pub(crate) fn validate(change: &Change) -> Result<(), DbErr> {
    if !is_workspace_fact(change) {
        return Ok(());
    }
    let row = &change.row;
    if !change.present || row["board_mac_id"].as_str() != Some(change.mac_id.as_str()) {
        return Err(DbErr::Custom(
            "Board workspace fact must be authored by its owner".into(),
        ));
    }
    validate_row(&change.table_name, row)
}

pub(crate) fn validate_row(table: &str, row: &serde_json::Value) -> Result<(), DbErr> {
    if !matches!(table, WORKTREE | FOLDER) {
        return Ok(());
    }
    let available = row["available"]
        .as_bool()
        .unwrap_or(row["available"].as_i64() == Some(1));
    let valid = if table == WORKTREE {
        if available {
            row["head_commit"].as_str().is_some_and(valid_head)
                && matches!(row["origin"].as_str(), Some("ticketry" | "t3" | "unknown"))
                && (row["branch"].is_null() || row["branch"].as_str().is_some_and(valid_branch))
        } else {
            row["branch"].is_null() && row["head_commit"].is_null() && row["origin"].is_null()
        }
    } else {
        row["repository_address"].is_null()
            || (available
                && row["repository_address"].as_str().is_some_and(|address| {
                    board_repository_address(address).as_deref() == Some(address)
                }))
    };
    if !valid {
        return Err(DbErr::Custom("Invalid board workspace presence".into()));
    }
    Ok(())
}

fn valid_head(head: &str) -> bool {
    matches!(head.len(), 40 | 64)
        && head
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

fn valid_branch(branch: &str) -> bool {
    !branch.is_empty()
        && branch.len() <= 1_024
        && !branch.starts_with('/')
        && !branch.contains("//")
        && !branch.contains("..")
        && !branch.contains("@{")
        && !branch.bytes().any(|byte| {
            byte.is_ascii_whitespace()
                || byte.is_ascii_control()
                || matches!(byte, b'\\' | b'~' | b'^' | b':' | b'?' | b'*' | b'[')
        })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn folder_fact() -> Change {
        Change {
            sequence: 1,
            change_id: "fixture".into(),
            mac_id: "source".into(),
            author: None,
            physical_ms: 1,
            logical: 0,
            table_name: FOLDER.into(),
            row_id: r#"["source","module"]"#.into(),
            seen: Default::default(),
            present: true,
            fields: vec!["available".into(), "repository_address".into()],
            row: json!({
                "board_mac_id": "source", "module_id": "module", "available": 1,
                "repository_address": "https://git.example/projects/repo.git",
            }),
        }
    }

    #[test]
    fn wire_facts_reject_cross_mac_ownership_and_unsanitized_addresses() {
        let mut change = folder_fact();
        assert!(validate(&change).is_ok());

        change.row["board_mac_id"] = json!("other");
        assert!(validate(&change).is_err());
        change.row["board_mac_id"] = json!("source");

        for invalid in [
            "/Users/fixture/secret-checkout",
            "file:///Users/fixture/secret-checkout",
            "https://credential@git.example/projects/repo.git",
            "https://git.example/projects/repo.git?token=secret",
        ] {
            change.row["repository_address"] = json!(invalid);
            assert!(validate(&change).is_err(), "{invalid}");
        }

        change.row["repository_address"] = json!(null);
        change.row["available"] = json!(0);
        assert!(validate(&change).is_ok());
    }
}
