use super::{baseline, field, sync, BoardBackend, BoardLink, Value};
use serde_json::json;

#[tokio::test]
async fn later_whole_issue_type_reorder_wins_on_both_boards() {
    let (left, _, project) = baseline().await;
    for name in ["First type", "Second type", "Third type"] {
        field(
            &left,
            "mutation($p:String!,$n:String!){worktrackerIssuetypeCreateOne(data:{projectId:$p,name:$n,level:\"task\"}){id}}",
            json!({"p": project, "n": name}),
            "worktrackerIssuetypeCreateOne",
        )
        .await;
    }
    let original = issue_types(&left, &project)
        .await
        .into_iter()
        .map(|row| row["id"].clone())
        .collect::<Vec<_>>();
    // Make every original position exact before copying the disconnected board.
    reorder(&left, &project, &original).await;
    let right = BoardBackend::joined_from(&left, 1_000).await;
    left.install_sync(&[&right]).await;

    let mut earlier = original.clone();
    earlier.swap(0, 1);
    let mut later = original;
    later.swap(1, 2);
    tokio::join!(
        reorder(&right, &project, &earlier),
        reorder(&left, &project, &later)
    );
    assert_order(&right, &project, &earlier).await;
    assert_order(&left, &project, &later).await;

    // The winning reorder left the first type in place. Its position still
    // has to beat the earlier reorder, which moved that type to second.
    sync(&left, &right, &mut BoardLink::new()).await;
    assert_order(&left, &project, &later).await;
    assert_order(&right, &project, &later).await;
}

async fn reorder(board: &BoardBackend, project: &str, ids: &[Value]) {
    field(
        board,
        "mutation($p:String!,$ids:[String!]!){reorder_issue_types(project_id:$p,ordered_ids:$ids){id}}",
        json!({"p": project, "ids": ids}),
        "reorder_issue_types",
    )
    .await;
}

async fn issue_types(board: &BoardBackend, project: &str) -> Vec<Value> {
    let rows = field(
        board,
        "query($p:String!){worktrackerIssuetype(filters:{projectId:{eq:$p}}){nodes{id sortOrder}}}",
        json!({"p": project}),
        "worktrackerIssuetype",
    )
    .await;
    let mut rows = rows["nodes"].as_array().unwrap().clone();
    rows.sort_by(|left, right| {
        left["sortOrder"]
            .as_i64()
            .unwrap()
            .cmp(&right["sortOrder"].as_i64().unwrap())
            .then_with(|| left["id"].as_str().cmp(&right["id"].as_str()))
    });
    rows
}

async fn assert_order(board: &BoardBackend, project: &str, expected: &[Value]) {
    let rows = issue_types(board, project).await;
    assert_eq!(rows.len(), expected.len());
    for (position, (row, id)) in rows.iter().zip(expected).enumerate() {
        assert_eq!(&row["id"], id, "type at position {position}");
        assert_eq!(row["sortOrder"], position, "stored position for {id}");
    }
}
