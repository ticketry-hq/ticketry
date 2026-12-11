use sea_orm::{ActiveModelTrait, ActiveValue::Set};
use serde_json::json;
use ticketry_entities::TicketHistoryActiveModel;

use super::{baseline, query, BoardBackend, Value};

const HISTORY_QUERY: &str =
    include_str!("../../../../src/features/work-items/operations/ticketHistory.graphql");

#[tokio::test]
async fn production_history_pages_keep_the_same_prefix_across_tied_times() {
    let (left, issue, project) = baseline().await;
    let right = BoardBackend::joined_from(&left, 1_000).await;
    let rows = (0..22)
        .map(|index| (format!("tie-{index:02}"), "2026-12-10T12:00:00.000Z"))
        .chain([
            ("a-newest".to_owned(), "2026-12-10T12:00:00.001Z"),
            ("z-oldest".to_owned(), "2026-12-10T11:59:59.999Z"),
        ])
        .collect::<Vec<_>>();
    let expected = std::iter::once("a-newest".to_owned())
        .chain((0..22).rev().map(|index| format!("tie-{index:02}")))
        .chain(std::iter::once("z-oldest".to_owned()))
        .collect::<Vec<_>>();

    // Model two replicas that received the same history in different orders.
    // Seed immutable rows directly to put exact timestamp ties across page 20.
    let issue = issue.replace('-', "");
    let project = project.replace('-', "");
    for (board, rows) in [
        (&left, rows.clone()),
        (&right, rows.into_iter().rev().collect()),
    ] {
        for (id, occurred_at) in rows {
            TicketHistoryActiveModel {
                id: Set(id),
                issue_id: Set(issue.clone()),
                project_id: Set(project.clone()),
                kind: Set("state_move".to_owned()),
                occurred_at: Set(occurred_at.to_owned()),
                field: Set("state".to_owned()),
                winning_value: Set(json!("Done")),
                replaced_value: Set(json!("Open")),
                ..Default::default()
            }
            .insert(board.database())
            .await
            .unwrap();
        }

        // Show older history increases the limit from 20 to 40 at offset 0.
        let first = page(board, &issue, 20).await;
        assert_eq!(first["pageInfo"]["hasNextPage"], true);
        assert_eq!(ids(&first), expected[..20]);
        let expanded = page(board, &issue, 40).await;
        assert_eq!(expanded["pageInfo"]["hasNextPage"], false);
        assert_eq!(ids(&expanded), expected);
        assert_eq!(
            first["nodes"].as_array().unwrap().as_slice(),
            &expanded["nodes"].as_array().unwrap()[..20]
        );
    }
}

async fn page(board: &BoardBackend, issue: &str, limit: usize) -> Value {
    query(
        board,
        HISTORY_QUERY,
        json!({"issueId": issue, "limit": limit}),
        "history",
    )
    .await
}

fn ids(page: &Value) -> Vec<&str> {
    page["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["id"].as_str().unwrap())
        .collect()
}
