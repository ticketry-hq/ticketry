use sea_orm::entity::prelude::*;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "stage_pipeline_step_attempts")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: String,
    pub pipeline_run_id: String,
    pub step_id: String,
    pub step_index: i32,
    pub attempt_number: i32,
    pub step_kind: String,
    pub purpose: String,
    pub status: String,
    pub agent_run_id: Option<String>,
    pub delivery_marker: Option<String>,
    pub exit_code: Option<i32>,
    pub full_log_path: Option<String>,
    pub agent_summary: Option<String>,
    pub output: Option<String>,
    pub failure_reason: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub merge_phase: Option<String>,
    pub requested_at: Option<String>,
    pub base_tip: Option<String>,
    pub integrated_range: Option<String>,
}

impl ActiveModelBehavior for ActiveModel {}
