use sea_orm::{
    ColumnTrait, ConnectionTrait, DbErr, EntityTrait, FromQueryResult, QueryFilter, QuerySelect,
};

use ticketry_entities::issue;

#[derive(FromQueryResult)]
pub struct HoldingScope {
    pub id: String,
    pub project_id: String,
    pub issue_type: String,
    pub module_id: Option<String>,
}

#[derive(FromQueryResult)]
pub struct AutomationScope {
    pub project_id: String,
    pub issue_type: String,
}

pub async fn automation_scope(
    database: &impl ConnectionTrait,
    issue_id: &str,
) -> Result<Option<AutomationScope>, DbErr> {
    issue::Entity::find()
        .select_only()
        .column(issue::Column::ProjectId)
        .column_as(issue::Column::Type, "issue_type")
        .filter(issue::Column::Id.eq(issue_id))
        .into_model::<AutomationScope>()
        .one(database)
        .await
}

pub async fn project_id(
    database: &impl ConnectionTrait,
    issue_id: &str,
) -> Result<Option<String>, DbErr> {
    issue::Entity::find()
        .select_only()
        .column(issue::Column::ProjectId)
        .filter(issue::Column::Id.eq(issue_id))
        .into_tuple::<String>()
        .one(database)
        .await
}

pub async fn ids_for_project(
    database: &impl ConnectionTrait,
    project_id: &str,
    issue_id: Option<&str>,
) -> Result<Vec<String>, DbErr> {
    let mut query = issue::Entity::find()
        .select_only()
        .column(issue::Column::Id)
        .filter(issue::Column::ProjectId.eq(project_id));
    if let Some(issue_id) = issue_id {
        query = query.filter(issue::Column::Id.eq(issue_id));
    }
    query.into_tuple::<String>().all(database).await
}

pub async fn holding_scopes(
    database: &impl ConnectionTrait,
    issue_ids: Vec<String>,
) -> Result<Vec<HoldingScope>, DbErr> {
    if issue_ids.is_empty() {
        return Ok(Vec::new());
    }
    issue::Entity::find()
        .select_only()
        .column(issue::Column::Id)
        .column(issue::Column::ProjectId)
        .column_as(issue::Column::Type, "issue_type")
        .column(issue::Column::ModuleId)
        .filter(issue::Column::Id.is_in(issue_ids))
        .into_model::<HoldingScope>()
        .all(database)
        .await
}

/// Both spellings of a Work Item id: hyphenated, as launch delivery writes
/// it, and compact, as graph runs write it. Seam queries match either with
/// `IN`; writes keep their own spelling. A value that is not a UUID is both.
pub fn work_item_id_forms(id: &str) -> [String; 2] {
    match uuid::Uuid::parse_str(id) {
        Ok(uuid) => [uuid.hyphenated().to_string(), uuid.simple().to_string()],
        Err(_) => [id.to_owned(), id.to_owned()],
    }
}

#[cfg(test)]
mod tests {
    use super::work_item_id_forms;

    #[test]
    fn a_hyphenated_and_a_compact_id_give_the_same_pair() {
        let pair = [
            "6f9619ff-8b86-d011-b42d-00cf4fc964ff".to_owned(),
            "6f9619ff8b86d011b42d00cf4fc964ff".to_owned(),
        ];
        assert_eq!(work_item_id_forms(&pair[0]), pair);
        assert_eq!(work_item_id_forms(&pair[1]), pair);
        assert_eq!(
            work_item_id_forms("task"),
            ["task".to_owned(), "task".to_owned()]
        );
    }
}
