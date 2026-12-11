use sea_orm::entity::prelude::*;

/// Last published module folder observation from its owning Mac.
#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "board_module_folder_presence")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub board_mac_id: String,
    #[sea_orm(primary_key, auto_increment = false)]
    pub module_id: String,
    pub available: bool,
    pub repository_address: Option<String>,
}

impl ActiveModelBehavior for ActiveModel {}
