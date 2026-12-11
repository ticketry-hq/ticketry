use std::path::PathBuf;

use ticketry_chat_host::{ChatHostExecutable, ChatHostStatus, ServerMode, write_server_mode};

use super::*;

fn installed() -> ChatHostExecutable {
    ChatHostExecutable::Installed {
        dir: PathBuf::from("/d/versions/0.1.14"),
        executable: PathBuf::from("/d/versions/0.1.14/t3"),
    }
}

#[test]
fn the_saved_mode_holds_unless_an_environment_setting_overrides_it() {
    let attached = LaunchChoice::choose(ServerMode::Attached, &installed(), false);
    assert_eq!(
        attached,
        LaunchChoice {
            mode: LaunchMode::Attached,
            overridden_by: None
        }
    );
    let not_installed = LaunchChoice::choose(
        ServerMode::Attached,
        &ChatHostExecutable::NotInstalled,
        false,
    );
    assert_eq!(
        not_installed.mode,
        LaunchMode::Attached,
        "nothing to install first"
    );
    let built_in = LaunchChoice::choose(ServerMode::BuiltIn, &installed(), false);
    assert_eq!(built_in, LaunchChoice::default());

    let overridden = LaunchChoice::choose(
        ServerMode::Attached,
        &ChatHostExecutable::Override(PathBuf::from("/x/t3")),
        false,
    );
    assert_eq!(overridden.mode, LaunchMode::BuiltIn);
    assert_eq!(overridden.overridden_by, Some("TICKETRY_T3_EXECUTABLE"));
    for executable in [
        ChatHostExecutable::DevelopmentFile(PathBuf::from("/x/dev.json")),
        installed(),
    ] {
        let dev = LaunchChoice::choose(ServerMode::Attached, &executable, true);
        assert_eq!(dev.mode, LaunchMode::BuiltIn, "{executable:?}");
        assert_eq!(dev.overridden_by, Some(DEV_ENDPOINT_VARIABLE));
    }
}

/// The old mode file supplies the initial preference for a profile that
/// has not yet chosen a device on the current version.
#[test]
fn a_legacy_mode_file_supplies_the_initial_preference() {
    let data = tempfile::tempdir().unwrap();
    let built_in = DesktopServiceState::new();
    let _ = built_in.chat_launch_mode.set(LaunchMode::BuiltIn);
    write_server_mode(data.path(), ServerMode::Attached).unwrap();
    assert_eq!(LaunchChoice::read(data.path()).mode, LaunchMode::Attached);
    assert!(!is_attached_launch(&built_in));

    let attached = DesktopServiceState::new();
    let _ = attached.chat_launch_mode.set(LaunchMode::Attached);
    write_server_mode(data.path(), ServerMode::BuiltIn).unwrap();
    assert!(is_attached_launch(&attached));
    assert!(
        !is_attached_launch(&DesktopServiceState::new()),
        "undecided is built-in"
    );
}

/// Plan S5, D-91: a view built on port A is rebuilt once the host is Ready
/// on port B, and only then.
#[test]
fn chat_views_are_rebuilt_when_the_ready_origin_moves() {
    let a = Some("http://127.0.0.1:47341".to_owned());
    let b = Some("http://127.0.0.1:47342".to_owned());
    let mut views = ViewOrigin::default();
    assert!(!views.moved(&ChatHostStatus::Starting, None));
    assert!(
        !views.moved(&ChatHostStatus::Ready, a.clone()),
        "the first origin"
    );
    assert!(!views.moved(&ChatHostStatus::Ready, a.clone()));
    assert!(!views.moved(&ChatHostStatus::Starting, None));
    assert!(!views.moved(&ChatHostStatus::Unreachable, b.clone()));
    assert!(views.moved(&ChatHostStatus::Ready, b.clone()));
    assert!(!views.moved(&ChatHostStatus::Ready, b));
}
