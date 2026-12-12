//! A document registry id is local to its Mac. Use a ticket-relative path
//! for board rows, including snapshots taken before the first reorder.
//! Run identities are already durable. No root directory crosses the link.

use serde_json::Value;

pub(crate) fn project_column(record: &str, field: &str) -> String {
    if field != "workspace_tab_order" {
        return format!("'{field}', {record}.\"{field}\"");
    }
    // The outer journal JSON contains the SQLite column as text. Concatenating
    // an empty string strips SQLite's JSON subtype even in a nested trigger.
    // Keep the first position across local roots. Omit local-only filenames
    // that fail the board's relative-path rules, even when macOS accepts them.
    format!(
        "'workspace_tab_order', (SELECT json_group_array(json(tab)) || '' FROM (SELECT tab FROM (
            SELECT entry.key AS position, CASE WHEN entry.value ->> 'kind' <> 'doc'
                       OR substr(entry.value ->> 'id', 1, 5) = 'path:'
                     THEN entry.value
                     WHEN length(CAST(doc.rel_path AS BLOB)) BETWEEN 1 AND 4096
                       AND instr(doc.rel_path, char(0)) = 0
                       AND instr(doc.rel_path, char(92)) = 0
                       AND doc.rel_path NOT GLOB ('*[' || char(1) || '-' || char(31)
                           || char(127) || '-' || char(159) || ']*')
                       AND instr('/' || doc.rel_path || '/', '//') = 0
                       AND instr('/' || doc.rel_path || '/', '/./') = 0
                       AND instr('/' || doc.rel_path || '/', '/../') = 0
                     THEN json_object('kind', 'doc', 'id', 'path:' || doc.rel_path)
                   END AS tab
            FROM json_each({record}.workspace_tab_order) entry
            LEFT JOIN design_documents doc
              ON doc.id = entry.value ->> 'id'
              AND replace(doc.task_id, '-', '') = replace({record}.id, '-', '')
        ) WHERE tab IS NOT NULL
          GROUP BY tab ->> 'kind', tab ->> 'id' ORDER BY min(position)))"
    )
}

pub(crate) fn valid(value: &Value) -> bool {
    let Some(tabs) = value
        .as_str()
        .and_then(|raw| serde_json::from_str::<Vec<Value>>(raw).ok())
    else {
        return false;
    };
    let mut seen = std::collections::BTreeSet::new();
    tabs.iter().all(|tab| {
        let Some(object) = tab.as_object() else {
            return false;
        };
        let id = tab["id"].as_str().unwrap_or_default();
        let kind = tab["kind"].as_str().unwrap_or_default();
        let well_formed = match kind {
            "details" | "changes" => object.len() == 1,
            "chat" | "terminal" => object.len() == 2 && !id.trim().is_empty(),
            "doc" => {
                object.len() == 2
                    && id
                        .strip_prefix("path:")
                        .is_some_and(crate::valid_board_relative_path)
            }
            _ => false,
        };
        well_formed && seen.insert((kind, id))
    })
}

#[cfg(test)]
mod tests {
    use super::valid;
    use serde_json::json;

    #[test]
    fn rejects_local_paths_duplicate_slots_and_unknown_fields() {
        for tabs in [
            json!([{"kind":"doc","id":"path:/Users/a/notes.md"}]),
            json!([{"kind":"doc","id":"path:../notes.md"}]),
            json!([{"kind":"details"},{"kind":"details"}]),
            json!([{"kind":"terminal","id":"run","root":"/tmp"}]),
        ] {
            assert!(!valid(&json!(tabs.to_string())));
        }
    }
}
