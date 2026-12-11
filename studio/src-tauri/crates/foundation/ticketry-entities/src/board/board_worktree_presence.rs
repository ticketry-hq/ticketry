use sea_orm::entity::prelude::*;

/// Last published Git observation from the checkout's owning Mac.
#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "board_worktree_presence")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub board_mac_id: String,
    #[sea_orm(primary_key, auto_increment = false)]
    pub worktree_id: String,
    pub task_id: String,
    pub module_id: Option<String>,
    pub available: bool,
    pub branch: Option<String>,
    pub head_commit: Option<String>,
    pub origin: Option<String>,
}

impl ActiveModelBehavior for ActiveModel {}
