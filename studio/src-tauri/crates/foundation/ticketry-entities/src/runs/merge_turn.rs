use sea_orm::entity::prelude::*;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "merge_turns")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: String,
    pub module_id: String,
    pub issue_id: String,
    pub worktree_id: String,
    pub agent_run_id: String,
    pub step_attempt_id: String,
    pub requested_at: String,
    pub status: String,
    pub acquired_at: Option<String>,
    pub lease_expires_at: Option<String>,
}

impl ActiveModelBehavior for ActiveModel {}
