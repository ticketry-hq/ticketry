use std::{
    future::pending,
    sync::atomic::{AtomicBool, Ordering},
};

use tauri::{AppHandle, Manager, Runtime};
use ticketry_settings::BoardPersonChoice;
use ticketry_work_management::activate_board_sharing;

use super::sharing_mac_fixture::{open_board, port_available, SharingMac};

/// Asks the link's next check to wait for something that never happens.
struct StallNextCheck(AtomicBool);

pub(super) async fn stall_when_asked<R: Runtime>(app: &AppHandle<R>) {
    let stall = app
        .try_state::<StallNextCheck>()
        .is_some_and(|stall| stall.0.swap(false, Ordering::SeqCst));
    if stall {
        pending::<()>().await;
    }
}

/// Before the watchdog, one step that never finished left the listener open
/// with nobody accepting until Ticketry was restarted.
#[tokio::test]
async fn a_link_stuck_in_its_check_is_replaced_by_one_that_answers() {
    let directory = tempfile::tempdir().unwrap();
    let (_guard, runtime) = open_board(directory.path()).await;
    activate_board_sharing(
        runtime.commands(),
        "Local Mac",
        BoardPersonChoice::new_person("Alex"),
    )
    .await
    .unwrap();
    let mut mac = SharingMac::start_with(directory.path(), &runtime, "stalled-link", |app| {
        app.manage(StallNextCheck(AtomicBool::new(true)));
    })
    .await;
    mac.bound_port("activation").await;
    let replacement = mac.bound_port("the stall").await;

    mac.stop().await;
    assert!(port_available(replacement));
}
