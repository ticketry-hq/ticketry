use sea_orm::entity::prelude::*;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "stage_pipeline_runs")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: String,
    pub decision_id: String,
    pub issue_id: String,
    pub issue_type_id: String,
    pub state_id: String,
    pub workflow_revision: i32,
    pub agent_run_id: Option<String>,
    pub worktree_id: Option<String>,
    pub checkout_path: String,
    #[seaography(ignore)]
    pub launch_configuration: String,
    pub pipeline_snapshot: String,
    pub status: String,
    pub current_step_index: i32,
    pub held_reason: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

impl ActiveModelBehavior for ActiveModel {}
