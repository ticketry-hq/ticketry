use sea_orm::entity::prelude::*;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "worktracker_ticket_history")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: String,
    pub issue_id: String,
    pub project_id: String,
    pub kind: String,
    pub occurred_at: String,
    pub field: String,
    pub winning_value: Json,
    pub replaced_value: Json,
    pub winning_mac_id: Option<String>,
    pub replaced_mac_id: Option<String>,
    pub winning_mac_name: Option<String>,
    pub replaced_mac_name: Option<String>,
    pub winning_person_label: Option<String>,
    pub replaced_person_label: Option<String>,
}

impl ActiveModelBehavior for ActiveModel {}
