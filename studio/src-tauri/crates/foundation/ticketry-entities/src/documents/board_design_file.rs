//! A board file version can wait for a local Module folder. The registered
//! Design Document remains the authority for local editor access.

use sea_orm::entity::prelude::*;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "board_design_file")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: String,
    pub task_id: String,
    pub relative_path: String,
    pub content_digest: Option<String>,
    pub local_observed_digest: Option<String>,
    pub local_observed_root: Option<String>,
    pub local_declined_digest: Option<String>,
}

impl ActiveModelBehavior for ActiveModel {}
