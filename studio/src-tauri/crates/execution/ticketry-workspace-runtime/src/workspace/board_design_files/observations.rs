//! Record what this Mac's design root holds for one shared path. These are
//! local columns: they never travel to another Board Mac.

use sea_orm::{sea_query::Expr, ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter};
use ticketry_entities::{BoardDesignFileColumn, BoardDesignFileEntity};

use super::file_decision::declined_marker;

/// The file at `root` now has `digest`. This is a fact about the disk, so it
/// holds whichever board version arrived meanwhile; it also ends a kept copy.
pub(super) async fn record_observed(
    database: &DatabaseConnection,
    id: &str,
    root: &str,
    digest: Option<&str>,
) -> Result<(), String> {
    BoardDesignFileEntity::update_many()
        .col_expr(
            BoardDesignFileColumn::LocalObservedDigest,
            Expr::value(digest),
        )
        .col_expr(BoardDesignFileColumn::LocalObservedRoot, Expr::value(root))
        .col_expr(
            BoardDesignFileColumn::LocalDeclinedDigest,
            Expr::value(Option::<String>::None),
        )
        .filter(BoardDesignFileColumn::Id.eq(id))
        .exec(database)
        .await
        .map_err(|error| error.to_string())?;
    Ok(())
}

/// Keep the differing copy at `root` against board version `shared`. Nothing
/// is recorded when another version arrived since the decision; the next
/// pass decides again against that one.
pub(super) async fn record_declined(
    database: &DatabaseConnection,
    id: &str,
    root: &str,
    kept: &str,
    shared: Option<&str>,
) -> Result<(), String> {
    let unchanged = match shared {
        Some(digest) => BoardDesignFileColumn::ContentDigest.eq(digest),
        None => BoardDesignFileColumn::ContentDigest.is_null(),
    };
    BoardDesignFileEntity::update_many()
        .col_expr(
            BoardDesignFileColumn::LocalObservedDigest,
            Expr::value(kept),
        )
        .col_expr(BoardDesignFileColumn::LocalObservedRoot, Expr::value(root))
        .col_expr(
            BoardDesignFileColumn::LocalDeclinedDigest,
            Expr::value(declined_marker(shared)),
        )
        .filter(BoardDesignFileColumn::Id.eq(id))
        .filter(unchanged)
        .exec(database)
        .await
        .map_err(|error| error.to_string())?;
    Ok(())
}
