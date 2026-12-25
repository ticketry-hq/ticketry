use sea_orm::{ConnectionTrait, DbErr};

use crate::{
    change::{DESTINATION_STATE_GROUP, STATE_GROUPS},
    classification::{Table, LINK_PRESENT, TABLES},
    clock::WALL_MILLIS,
};

pub(crate) async fn install(database: &impl ConnectionTrait) -> Result<(), DbErr> {
    crate::order::install(database).await?;
    crate::classification::verify(database).await?;
    crate::sprint_start::seed_existing(database).await?;
    for table in TABLES.values().filter(|table| !table.identity.is_empty()) {
        install_table(database, table).await?;
    }
    crate::run_presence::install_capture(database).await?;
    install_assignment_authorship(database).await?;
    crate::run_presence::observe_live_conversations(database).await
}

async fn install_assignment_authorship(database: &impl ConnectionTrait) -> Result<(), DbErr> {
    // The Person row exists before the Mac can reference it. Finish its
    // author snapshot in the same assignment transaction.
    database
        .execute_unprepared("DROP TRIGGER IF EXISTS board_sync_first_person_author")
        .await?;
    for operation in ["INSERT", "UPDATE"] {
        let name = format!("board_sync_assignment_author_{operation}");
        database
            .execute_unprepared(&format!(
                "DROP TRIGGER IF EXISTS {name};
                 CREATE TRIGGER {name}
                 AFTER {operation} ON board_macs
                 WHEN EXISTS (
                     SELECT 1 FROM board_sync_clock WHERE singleton = 1
                       AND applying = 0 AND mac_id = NEW.id
                 )
                 BEGIN
                     UPDATE board_sync_changes SET author_json = (
                         SELECT json_object('person_id', id, 'person_name', name, 'mac_name', NEW.name)
                         FROM board_people WHERE id = NEW.person_id
                     )
                     WHERE table_name = 'board_people' AND row_id = NEW.person_id
                       AND mac_id = NEW.id AND author_json IS NULL;
                 END;"
            ))
            .await?;
    }
    Ok(())
}

async fn install_table(database: &impl ConnectionTrait, table: &Table) -> Result<(), DbErr> {
    let name = table.name;
    for operation in ["INSERT", "UPDATE", "DELETE", "IDENTITY"] {
        database
            .execute_unprepared(&format!(
                "DROP TRIGGER IF EXISTS board_sync_{name}_{operation}"
            ))
            .await?;
    }

    if table.is_link() {
        let fields = format!("json_array('{LINK_PRESENT}')");
        capture(database, table, "INSERT", "NEW", &fields, "1", true).await?;
        if table.holds_attachments() {
            capture(
                database,
                table,
                "UPDATE",
                "NEW",
                &fields,
                "OLD.content_digest IS NULL",
                true,
            )
            .await?;
        }
        let delete_condition = if table.holds_attachments() || name == "worktracker_issue_labels" {
            // A removal caused by deleting the ticket belongs to its tombstone.
            "EXISTS (SELECT 1 FROM worktracker_issue WHERE id = OLD.issue_id)"
        } else {
            "1"
        };
        return capture(
            database,
            table,
            "DELETE",
            "OLD",
            &fields,
            delete_condition,
            false,
        )
        .await;
    }

    let fields: Vec<_> = table.mutable_fields().collect();
    let inserted = format!(
        "json_array({})",
        fields
            .iter()
            .map(|field| format!("'{field}'"))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let group = order_group(name);
    let changed = fields
        .iter()
        .map(|field| {
            let changed = format!("OLD.\"{field}\" IS NOT NEW.\"{field}\"");
            if crate::order::position_column(name) == Some(*field) {
                format!("({changed} OR {group})")
            } else {
                changed
            }
        })
        .collect::<Vec<_>>();
    let updated = format!(
        "(SELECT json_group_array(field) FROM ({}) WHERE changed)",
        fields
            .iter()
            .zip(&changed)
            .map(|(field, condition)| format!("SELECT '{field}' AS field, {condition} AS changed"))
            .collect::<Vec<_>>()
            .join(" UNION ALL "),
    );
    let mut insert_condition = "1".to_owned();
    let mut update_condition = changed.join(" OR ");
    let mut update_fields = updated;
    if let Some(identity) = crate::identity::capture_key(name) {
        // The database assigns an identity even to inserts that bypass
        // authored GraphQL. The identity fill is the single captured insert.
        database
            .execute_unprepared(&format!(
                "CREATE TRIGGER board_sync_{name}_IDENTITY AFTER INSERT ON \"{name}\"
             WHEN NEW.board_sync_id IS NULL BEGIN
                UPDATE \"{name}\" SET board_sync_id = {identity} WHERE id = NEW.id;
             END;"
            ))
            .await?;
        insert_condition = "NEW.board_sync_id IS NOT NULL".to_owned();
        update_condition = format!(
            "NEW.board_sync_id IS NOT NULL AND (OLD.board_sync_id IS NULL OR {update_condition})"
        );
        update_fields =
            format!("CASE WHEN OLD.board_sync_id IS NULL THEN {inserted} ELSE {update_fields} END");
    }
    capture(
        database,
        table,
        "INSERT",
        "NEW",
        &inserted,
        &insert_condition,
        true,
    )
    .await?;
    if table.name == "worktracker_issue" {
        capture(database, table, "DELETE", "OLD", "'[]'", "1", false).await?;
    } else if crate::identity::slot_columns(name).is_some() {
        capture(
            database,
            table,
            "DELETE",
            "OLD",
            "'[]'",
            "OLD.board_sync_id IS NOT NULL",
            false,
        )
        .await?;
    }
    capture(
        database,
        table,
        "UPDATE",
        "NEW",
        &update_fields,
        &update_condition,
        true,
    )
    .await
}

fn order_group(table: &str) -> String {
    format!("EXISTS (SELECT 1 FROM board_sync_order_group WHERE table_name = '{table}')")
}

async fn capture(
    database: &impl ConnectionTrait,
    table: &Table,
    operation: &str,
    record: &str,
    fields: &str,
    condition: &str,
    present: bool,
) -> Result<(), DbErr> {
    let name = table.name;
    let keys = table
        .identity
        .iter()
        .map(|key| format!("{record}.\"{key}\""))
        .collect::<Vec<_>>();
    let identity = if keys.len() == 1 {
        keys[0].clone()
    } else {
        format!("json_array({})", keys.join(", "))
    };
    let row = table
        .fields
        .keys()
        .map(|field| crate::workspace_tabs::project_column(record, field))
        .collect::<Vec<_>>()
        .join(", ");
    let (timing, retained) = if name == "worktracker_issue" && operation == "DELETE" {
        ("BEFORE", crate::apply::ticket_contents::capture_sql(record))
    } else {
        ("AFTER", String::new())
    };
    let row = format!("json_object({row}{retained})");
    let row = if name == "worktracker_issue" && present {
        // Read the destination in the same transaction as the authored move.
        // A null lookup omits the metadata, including on old nonstandard states.
        let state_changed = if operation == "INSERT" {
            "1"
        } else {
            "OLD.state_id IS NOT NEW.state_id"
        };
        let groups = STATE_GROUPS.map(|group| format!("'{group}'")).join(", ");
        format!(
            "json_patch({row}, json_object('{DESTINATION_STATE_GROUP}',
                (SELECT \"group\" FROM worktracker_state
                 WHERE id = {record}.state_id AND ({state_changed}) AND \"group\" IN ({groups}))))"
        )
    } else {
        row
    };
    let present = i32::from(present);
    let row_filter = table.capture_row_filter(record);
    let group = if operation == "UPDATE" && crate::order::position_column(name).is_some() {
        order_group(name)
    } else {
        "0".to_owned()
    };
    let group_consumption = if group == "0" {
        String::new()
    } else {
        format!(
            "DELETE FROM board_sync_order_group WHERE table_name = '{name}' AND remaining = 1;
             UPDATE board_sync_order_group SET remaining = remaining - 1 WHERE table_name = '{name}';"
        )
    };
    let author = if name == "board_people" && operation == "INSERT" {
        "NULL"
    } else {
        "(SELECT json_object('person_id', person.id, 'person_name', person.name, 'mac_name', mac.name)
          FROM board_macs mac JOIN board_people person ON person.id = mac.person_id
          WHERE mac.id = board_sync_clock.mac_id)"
    };
    let sprint_start = crate::sprint_start::capture_sql(name, record, fields);
    database.execute_unprepared(&format!(
        "CREATE TRIGGER board_sync_{name}_{operation}
        {timing} {operation} ON \"{name}\"
        WHEN (SELECT applying FROM board_sync_clock WHERE singleton = 1) = 0
          AND NOT EXISTS (
              SELECT 1 FROM board_mac_departures WHERE target_mac_id =
                 (SELECT mac_id FROM board_sync_clock WHERE singleton = 1)
                AND '{name}' <> 'board_mac_departures'
          )
          AND ({condition}) AND ({row_filter})
        BEGIN
            UPDATE board_sync_clock SET
                logical = CASE WHEN {WALL_MILLIS} > physical_ms THEN 0 ELSE logical + 1 END,
                physical_ms = MAX(physical_ms, {WALL_MILLIS})
                WHERE singleton = 1 AND NOT ({group});
            INSERT INTO board_sync_changes(change_id, mac_id, physical_ms, logical, table_name, row_id, fields, row_json, seen_json, present, author_json)
            SELECT lower(hex(randomblob(16))), mac_id, physical_ms, logical, '{name}', {identity},
                {fields}, {row},
                (SELECT json_group_object(mac_id, json_array(physical_ms, logical)) FROM board_sync_frontier), {present}, {author}
            FROM board_sync_clock WHERE singleton = 1;
            INSERT INTO board_sync_field_stamps(table_name, row_id, field, physical_ms, logical, mac_id)
            SELECT '{name}', {identity}, value, physical_ms, logical, mac_id
            FROM board_sync_clock, json_each({fields}) WHERE singleton = 1
            ON CONFLICT(table_name, row_id, field) DO UPDATE SET
                physical_ms = excluded.physical_ms, logical = excluded.logical, mac_id = excluded.mac_id;
            {sprint_start}
            INSERT INTO board_sync_frontier(mac_id, physical_ms, logical)
            SELECT mac_id, physical_ms, logical FROM board_sync_clock
            WHERE singleton = 1 AND (NOT ({group}) OR EXISTS (
                SELECT 1 FROM board_sync_order_group WHERE table_name = '{name}' AND remaining = 1
            ))
            ON CONFLICT(mac_id) DO UPDATE SET physical_ms = excluded.physical_ms, logical = excluded.logical;
            {group_consumption}
        END;"
    )).await?;
    Ok(())
}
