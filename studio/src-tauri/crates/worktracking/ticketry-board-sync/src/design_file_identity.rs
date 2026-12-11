//! A shared file has an identity independent of the Mac's local design root.

use serde_json::Value;
use uuid::Uuid;

/// The synced table that carries one whole file version per path.
pub(crate) const TABLE: &str = "board_design_file";

pub fn board_design_file_id(ticket: &str, relative_path: &str) -> Option<String> {
    let ticket = Uuid::parse_str(ticket).ok()?;
    if ticket.is_nil() || !valid_relative_path(relative_path) {
        return None;
    }
    let key = format!("ticketry/design-file/{}/{relative_path}", ticket.simple());
    Some(
        Uuid::new_v5(&Uuid::NAMESPACE_URL, key.as_bytes())
            .simple()
            .to_string(),
    )
}

pub(crate) fn valid_row(row: &Value) -> bool {
    let Some(ticket) = row["task_id"].as_str() else {
        return false;
    };
    let Some(relative_path) = row["relative_path"].as_str() else {
        return false;
    };
    let Some(expected) = board_design_file_id(ticket, relative_path) else {
        return false;
    };
    row["id"] == expected
        && (row["content_digest"].is_null()
            || row["content_digest"]
                .as_str()
                .is_some_and(crate::blob_store::valid_digest))
}

pub fn valid_relative_path(path: &str) -> bool {
    path.len() <= 4096
        && !path
            .chars()
            .any(|character| character.is_control() || character == '\\')
        && path
            .split('/')
            .all(|component| !matches!(component, "" | "." | ".."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_keys_require_a_ticket_and_an_unambiguous_relative_path() {
        let ticket = Uuid::from_u128(2);
        assert_eq!(
            board_design_file_id(&ticket.to_string(), "notes/image.png"),
            board_design_file_id(&ticket.simple().to_string(), "notes/image.png")
        );
        assert_ne!(
            board_design_file_id(&ticket.to_string(), "image.png"),
            board_design_file_id(&ticket.to_string(), "notes/image.png")
        );
        for path in [
            "",
            "/root.md",
            "notes/../root.md",
            "./root.md",
            "notes//root.md",
            "a\\root.md",
        ] {
            assert!(
                board_design_file_id(&ticket.to_string(), path).is_none(),
                "{path}"
            );
        }
    }
}
