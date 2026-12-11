use sea_orm::entity::prelude::*;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "board_chat_move_receipts")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub operation_id: String,
    pub issue_id: String,
    pub source_mac_id: String,
    pub source_run_id: String,
    pub source_environment_id: String,
    pub source_thread_id: String,
    pub destination_mac_id: String,
    pub destination_run_id: String,
    pub destination_environment_id: String,
    pub destination_thread_id: String,
    pub workflow_chat: bool,
    pub phase: String,
    pub launch_request_id: Option<String>,
    pub requester_person_id: Option<String>,
    pub requires_remote_launch_consent: Option<bool>,
    pub failure_before_launch: Option<String>,
}

impl ActiveModelBehavior for ActiveModel {}
