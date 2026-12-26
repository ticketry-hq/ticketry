use std::os::unix::fs::PermissionsExt;

use super::*;

#[test]
fn phones_survive_a_restart_and_the_file_never_holds_a_token() {
    let directory = tempfile::tempdir().unwrap();
    let (devices, problem) = PairedDevices::open(directory.path());
    assert_eq!(problem, None);
    assert!(!devices.enabled(), "off by default");
    devices.set_enabled(true).unwrap();
    let phone = devices.add("Test phone", Utc::now()).unwrap();

    let path = directory.path().join(FILE_NAME);
    let written = fs::read_to_string(&path).unwrap();
    assert!(!written.contains(&phone.token));
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );

    let (reopened, _) = PairedDevices::open(directory.path());
    assert!(reopened.enabled());
    assert_eq!(reopened.mac_id(), devices.mac_id());
    assert_eq!(reopened.list()[0].name, "Test phone");
    assert!(reopened.admit(&phone.token, Utc::now()).is_some());
    assert!(reopened.admit("another token", Utc::now()).is_none());
}

#[test]
fn a_visit_is_noted_at_most_once_a_minute() {
    let directory = tempfile::tempdir().unwrap();
    let (devices, _) = PairedDevices::open(directory.path());
    let start = Utc::now();
    let phone = devices.add("Test phone", start).unwrap();
    let seen = || devices.list()[0].last_seen_at.clone();
    assert_eq!(seen(), None);
    devices.admit(&phone.token, start).unwrap();
    assert_eq!(seen(), Some(moment(start)));
    devices
        .admit(&phone.token, start + Duration::seconds(50))
        .unwrap();
    assert_eq!(seen(), Some(moment(start)));
    let later = start + Duration::seconds(61);
    devices.admit(&phone.token, later).unwrap();
    assert_eq!(seen(), Some(moment(later)));
}

#[test]
fn removing_a_phone_refuses_its_token_and_signals_its_streams() {
    let directory = tempfile::tempdir().unwrap();
    let (devices, _) = PairedDevices::open(directory.path());
    let phone = devices.add("Test phone", Utc::now()).unwrap();
    let other = devices.add("Other phone", Utc::now()).unwrap();
    let admitted = devices.admit(&phone.token, Utc::now()).unwrap();
    let kept = devices.admit(&other.token, Utc::now()).unwrap();

    devices.remove(&phone.id).unwrap();
    devices.remove("already gone").unwrap();

    assert!(admitted.removed.is_cancelled());
    assert!(!kept.removed.is_cancelled());
    assert!(devices.admit(&phone.token, Utc::now()).is_none());
    assert_eq!(devices.list().len(), 1);
}

#[test]
fn an_unreadable_file_is_reported_and_kept_until_the_link_is_turned_on() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(FILE_NAME);
    fs::write(&path, "not json").unwrap();
    let (devices, problem) = PairedDevices::open(directory.path());
    assert!(problem.unwrap().contains("could not be read"));
    assert!(!devices.enabled());
    assert_eq!(fs::read_to_string(&path).unwrap(), "not json");
    devices.set_enabled(true).unwrap();
    let (reopened, problem) = PairedDevices::open(directory.path());
    assert_eq!(problem, None);
    assert!(reopened.enabled());
}
