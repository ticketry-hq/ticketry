use serde_json::{json, Value};

use super::super::{baseline, sync, whole_board::field, BoardBackend, BoardLink};

#[tokio::test]
async fn offline_sprint_starts_converge_and_the_earlier_sprint_can_start_again() {
    let (left, mut right, earlier, later) = boards().await;
    update_status(&left, &earlier, "active").await;
    update_status(&right, &later, "active").await;
    let mut link = BoardLink::new();
    sync(&left, &right, &mut link).await;
    for board in [&left, &right] {
        assert_eq!(read(board, &earlier).await["status"], "planned");
        assert_eq!(read(board, &later).await["status"], "active");
    }

    right.restart().await;
    field(
        &left,
        r#"mutation($id:String!){update_sprint(id:$id,name:"Renamed planned sprint"){id}}"#,
        json!({"id":earlier}),
        "update_sprint",
    )
    .await;
    update_status(&right, &later, "completed").await;
    for _ in 0..3 {
        sync(&left, &right, &mut link).await;
    }
    for board in [&left, &right] {
        let row = read(board, &earlier).await;
        assert_eq!(row["status"], "planned");
        assert_eq!(row["name"], "Renamed planned sprint");
        assert_eq!(read(board, &later).await["status"], "completed");
    }

    left.set_clock_millis(1).await;
    update_status(&left, &earlier, "active").await;
    sync(&left, &right, &mut link).await;
    assert_eq!(read(&right, &earlier).await["status"], "active");
    assert_eq!(read(&right, &later).await["status"], "completed");
}

#[tokio::test]
async fn a_completed_sprint_keeps_its_newer_start_when_an_older_start_arrives() {
    let (left, mut right, earlier, later) = boards().await;
    update_status(&left, &earlier, "active").await;
    update_status(&right, &later, "active").await;
    update_status(&right, &later, "completed").await;
    right.restart().await;

    let mut link = BoardLink::new();
    for _ in 0..3 {
        sync(&left, &right, &mut link).await;
    }
    for board in [&left, &right] {
        assert_eq!(read(board, &earlier).await["status"], "planned");
        assert_eq!(read(board, &later).await["status"], "completed");
    }
}

async fn boards() -> (BoardBackend, BoardBackend, Value, Value) {
    let (left, _, project) = baseline().await;
    let earlier = create(&left, &project, "Earlier start").await;
    let later = create(&left, &project, "Later start").await;
    let right = BoardBackend::joined_from(&left, 1_000).await;
    left.install_sync(&[&right]).await;
    left.set_clock_millis(3_000).await;
    right.set_clock_millis(4_000).await;
    (left, right, earlier, later)
}

async fn create(board: &BoardBackend, project: &str, name: &str) -> Value {
    field(
        board,
        "mutation($p:String!,$name:String!){worktrackerSprintCreateOne(data:{projectId:$p,name:$name}){id}}",
        json!({"p":project,"name":name}),
        "worktrackerSprintCreateOne",
    )
    .await["id"]
        .clone()
}

async fn update_status(board: &BoardBackend, id: &Value, status: &str) {
    field(
        board,
        "mutation($id:String!,$status:String!){update_sprint(id:$id,status:$status){id}}",
        json!({"id":id,"status":status}),
        "update_sprint",
    )
    .await;
}

async fn read(board: &BoardBackend, id: &Value) -> Value {
    field(
        board,
        "query($id:String!){worktrackerSprint(filters:{id:{eq:$id}}){nodes{id status name}}}",
        json!({"id":id}),
        "worktrackerSprint",
    )
    .await["nodes"][0]
        .clone()
}
