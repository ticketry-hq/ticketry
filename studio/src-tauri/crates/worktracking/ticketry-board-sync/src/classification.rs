use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use sea_orm::{ConnectionTrait, DbBackend, DbErr, Statement};
use serde_json::Value;

use crate::change::Change;

pub(crate) static TABLES: LazyLock<BTreeMap<&'static str, Table>> = LazyLock::new(|| {
    let mut tables = BTreeMap::new();
    for (name, table) in include_str!("classification.txt")
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(parse)
    {
        assert!(
            tables.insert(name, table).is_none(),
            "duplicate table {name}"
        );
    }
    tables
});

pub(crate) const LINK_PRESENT: &str = "present";

#[derive(Clone, Copy, PartialEq, Eq)]
enum RowScope {
    Board,
    PersonPreferences,
    LocalMacAssociation,
    AuthoredHistory,
    MembershipDeparture,
    Attachment,
}

pub(crate) struct Table {
    pub name: &'static str,
    pub identity: Vec<&'static str>,
    pub fields: BTreeMap<&'static str, &'static str>,
    deferred: Vec<&'static str>,
    local: Vec<&'static str>,
    row_scope: RowScope,
}

impl Table {
    /// Attachment records: link-shaped rows that travel only once their bytes
    /// have a content digest.
    pub fn holds_attachments(&self) -> bool {
        self.row_scope == RowScope::Attachment
    }

    pub fn is_link(&self) -> bool {
        self.holds_attachments()
            || (self.identity.len() > 1 && self.mutable_fields().next().is_none())
    }

    pub fn mutable_fields(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.fields
            .keys()
            .copied()
            .filter(|field| !self.identity.contains(field))
    }

    pub fn capture_row_filter(&self, record: &str) -> String {
        let local_mac = "(SELECT mac_id FROM board_sync_clock WHERE singleton = 1)";
        match self.row_scope {
            RowScope::Board | RowScope::MembershipDeparture => "1".to_owned(),
            RowScope::AuthoredHistory => format!("{record}.kind IN ('state_move', 'file_too_large')"),
            RowScope::Attachment => format!("{record}.content_digest IS NOT NULL"),
            RowScope::LocalMacAssociation => format!("{record}.id = {local_mac}"),
            RowScope::PersonPreferences => {
                let keys = ticketry_settings::PERSONAL_PREFERENCE_KEYS
                    .iter()
                    .map(|key| format!("'{key}'"))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!(
                    "{record}.scope = ('person:' || (
                        SELECT person_id FROM board_macs WHERE id = {local_mac}
                    )) AND {record}.key IN ({keys}) AND json_valid({record}.value)"
                )
            }
        }
    }

    pub fn owns_mac_association(&self) -> bool {
        self.row_scope == RowScope::LocalMacAssociation
    }

    /// Initial join includes existing Board Macs and authored history from
    /// every Mac. Stored Person settings are still restricted to known keys.
    pub fn snapshot_filter(&self, record: &str) -> String {
        if self.row_scope == RowScope::Attachment {
            return self.capture_row_filter(record);
        }
        if self.row_scope != RowScope::PersonPreferences {
            return "1".to_owned();
        }
        let keys = ticketry_settings::PERSONAL_PREFERENCE_KEYS
            .iter()
            .map(|key| format!("'{key}'"))
            .collect::<Vec<_>>()
            .join(", ");
        format!(
            "{record}.scope IN (SELECT 'person:' || id FROM board_people)
            AND {record}.key IN ({keys}) AND json_valid({record}.value)"
        )
    }

    pub fn valid_authorship(&self, change: &Change) -> bool {
        match self.row_scope {
            RowScope::MembershipDeparture => {
                change.row["author_mac_id"].as_str() == Some(change.mac_id.as_str())
            }
            RowScope::Board | RowScope::AuthoredHistory | RowScope::Attachment => true,
            RowScope::LocalMacAssociation => {
                change.mac_id == change.row_id
                    && change.author.as_ref().is_some_and(|author| {
                        change.row["person_id"] == author.person_id
                            && change.row["name"] == author.mac_name
                    })
            }
            RowScope::PersonPreferences => change.author.as_ref().is_some_and(|author| {
                change.row["scope"]
                    .as_str()
                    .and_then(|scope| scope.strip_prefix("person:"))
                    == Some(author.person_id.as_str())
            }),
        }
    }

    pub fn valid_identity(&self, identity: &[&str], row: &Value) -> bool {
        if self.row_scope == RowScope::MembershipDeparture {
            return crate::membership::valid_identity(identity, row);
        }
        if self.name == crate::design_file_identity::TABLE && !crate::design_file_identity::valid_row(row) {
            return false;
        }
        if self.row_scope == RowScope::Attachment {
            if !row["content_digest"]
                .as_str()
                .is_some_and(crate::blob_store::valid_digest)
                || !row["issue_id"]
                    .as_str()
                    .is_some_and(|id| uuid::Uuid::parse_str(id).is_ok())
                || !row["size"]
                    .as_u64()
                    .is_some_and(|size| size <= crate::MAX_BOARD_FILE_BYTES)
            {
                return false;
            }
        }
        if self.row_scope == RowScope::PersonPreferences {
            let [scope, key] = identity else {
                return false;
            };
            return scope.strip_prefix("person:").is_some_and(|id| {
                id.len() == 32
                    && id
                        .bytes()
                        .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
            }) && ticketry_settings::PERSONAL_PREFERENCE_KEYS.contains(key)
                && row["value"]
                    .as_str()
                    .is_some_and(|value| serde_json::from_str::<Value>(value).is_ok());
        }
        if let Some(columns) = crate::identity::slot_columns(self.name) {
            let bindings = columns.iter().map(|column| row[*column].as_str());
            let Some(bindings) = bindings.collect::<Option<Vec<_>>>() else {
                return false;
            };
            return bindings.iter().all(|id| uuid::Uuid::parse_str(id).is_ok())
                && identity.len() == 1
                && identity[0] == serde_json::json!(bindings).to_string();
        }
        identity
            .iter()
            .all(|key| uuid::Uuid::parse_str(key).is_ok())
    }

    pub fn valid_value(&self, field: &str, value: &Value) -> bool {
        if field == "workspace_tab_order" && self.name == "worktracker_issue" {
            return crate::workspace_tabs::valid(value);
        }
        match self.fields.get(field).copied() {
            Some(kind) if value.is_null() => kind.ends_with('?'),
            Some("t" | "t?") => value.is_string(),
            Some("i" | "i?") => value.as_i64().is_some(),
            Some("b" | "b?") => matches!(value.as_i64(), Some(0 | 1)),
            _ => false,
        }
    }

    fn columns(&self) -> BTreeSet<&'static str> {
        self.fields
            .keys()
            .copied()
            .chain(self.deferred.iter().copied())
            .chain(self.local.iter().copied())
            .collect()
    }
}

fn parse(line: &'static str) -> (&'static str, Table) {
    let parts: Vec<_> = line.split('|').collect();
    let name = parts[0];
    let identity: Vec<_> = parts[1].split_whitespace().collect();
    let fields: BTreeMap<_, _> = parts[2]
        .split_whitespace()
        .map(|field| field.split_once(':').expect("typed board classification"))
        .collect();
    let deferred: Vec<_> = parts[3].split_whitespace().collect();
    let local: Vec<_> = parts[4].split_whitespace().collect();
    let row_scope = match parts.get(5).copied() {
        None => RowScope::Board,
        Some("person_preferences") => RowScope::PersonPreferences,
        Some("local_mac_association") => RowScope::LocalMacAssociation,
        Some("authored_history") => RowScope::AuthoredHistory,
        Some("attachment") => RowScope::Attachment,
        Some("membership_departure") => RowScope::MembershipDeparture,
        Some(other) => panic!("unclassified row scope {other} in {name}"),
    };
    let expected_columns = fields.len() + deferred.len() + local.len();
    let table = Table {
        name,
        identity,
        fields,
        deferred,
        local,
        row_scope,
    };
    assert_eq!(
        table.columns().len(),
        expected_columns,
        "duplicate column in {name}"
    );
    assert!(table
        .identity
        .iter()
        .all(|field| table.fields.contains_key(field)));
    (name, table)
}

/// Fail closed when a migration adds a table or changes a classified column.
pub(crate) async fn verify(database: &impl ConnectionTrait) -> Result<(), DbErr> {
    let rows = database
        .query_all_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT s.name AS table_name, x.name AS column_name FROM sqlite_schema s
             JOIN pragma_table_xinfo(s.name) x
             WHERE s.type = 'table' AND s.name NOT GLOB 'sqlite_*'",
        ))
        .await?;
    let mut actual = BTreeMap::<String, BTreeSet<String>>::new();
    for row in rows {
        actual
            .entry(row.try_get("", "table_name")?)
            .or_default()
            .insert(row.try_get("", "column_name")?);
    }
    for (name, columns) in &actual {
        let Some(table) = TABLES.get(name.as_str()) else {
            return Err(DbErr::Custom(format!("unclassified board table {name}")));
        };
        let expected: BTreeSet<_> = table.columns().into_iter().map(str::to_owned).collect();
        if columns != &expected {
            return Err(DbErr::Custom(format!(
                "board classification drift in {name}: unclassified {:?}, absent {:?}",
                columns.difference(&expected).collect::<Vec<_>>(),
                expected.difference(columns).collect::<Vec<_>>(),
            )));
        }
    }
    for name in TABLES.keys() {
        if !actual.contains_key(*name) {
            return Err(DbErr::Custom(format!(
                "classified board table {name} is absent"
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn provider_catalog_ledgers_are_per_mac() {
        for migration in ticketry_settings::provider_catalog_migrations().unwrap() {
            let table = &super::TABLES[migration.ledger_table()];
            assert!(table.fields.is_empty(), "{}", table.name);
            assert!(table.deferred.is_empty(), "{}", table.name);
            assert_eq!(
                table.local,
                ["singleton", "version", "migration_id", "source_commit", "applied_at"],
                "{}",
                table.name
            );
        }
    }
}
