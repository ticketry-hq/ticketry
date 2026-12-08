//! A fake `t3` for the phone tests: it records each argv and answers pairing
//! create, list and revoke, session list and revoke, and `connect status` from
//! files the test writes. It touches no real T3 home.

use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

use crate::host_config::ChatHostConfig;

/// The credential every canned pairing carries. Tests assert it never appears
/// in a Debug, Display or payload.
pub(crate) const CANNED_CREDENTIAL: &str = "phone-secret+Zq/9";

const PHONE_T3: &str = r#"#!/bin/sh
STATE="__STATE__"
echo "$*" >> "$STATE/argv"
echo "$T3CODE_HOME $T3CODE_TELEMETRY_ENABLED" >> "$STATE/env"
answer() {
  if [ -f "$STATE/$1.delay" ]; then sleep "$(cat "$STATE/$1.delay")"; fi
  if [ -f "$STATE/$1.exit" ]; then cat "$STATE/$1.out" 2>/dev/null; exit "$(cat "$STATE/$1.exit")"; fi
  cat "$STATE/$1.json" 2>/dev/null || echo "$2"
  exit 0
}
case "$1 $2 $3" in
  "auth pairing create") answer pairing-create '{}' ;;
  "auth pairing list") answer pairing-list '[]' ;;
  "auth pairing revoke") answer pairing-revoke '' ;;
  "auth session list") answer session-list '[]' ;;
  "auth session revoke")
    if [ -f "$STATE/session-list.after-revoke" ]; then
      mv "$STATE/session-list.after-revoke" "$STATE/session-list.json"
    fi
    answer session-revoke '' ;;
  "connect status --json") answer connect-status '{}' ;;
  *) exit 2 ;;
esac
"#;

/// A shell-script `t3` with its own state folder and data directory.
pub(crate) struct PhoneFake {
    root: tempfile::TempDir,
}

impl PhoneFake {
    pub(crate) fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let state = root.path().join("state");
        std::fs::create_dir_all(&state).unwrap();
        std::fs::create_dir_all(root.path().join("data")).unwrap();
        let script = root.path().join("t3");
        std::fs::write(
            &script,
            PHONE_T3.replace("__STATE__", state.to_str().unwrap()),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
        let fake = Self { root };
        fake.set_pairing_create(&serde_json::json!({
            "id": "pair-1",
            "credential": CANNED_CREDENTIAL,
            "expiresAt": "2026-12-08T10:05:00.000Z",
            "label": "ticketry-phone",
            "scopes": ["orchestration:read", "orchestration:operate"],
        }));
        fake
    }

    pub(crate) fn data_dir(&self) -> PathBuf {
        self.root.path().join("data")
    }

    /// A configuration on an unused port in this fake's data directory.
    pub(crate) fn config(&self) -> ChatHostConfig {
        self.config_on(1)
    }

    pub(crate) fn config_on(&self, port: u16) -> ChatHostConfig {
        ChatHostConfig::new(self.root.path().join("t3"), port, &self.data_dir()).unwrap()
    }

    fn state(&self, name: &str) -> PathBuf {
        self.root.path().join("state").join(name)
    }

    fn write(&self, name: &str, value: &str) {
        std::fs::write(self.state(name), value).unwrap();
    }

    /// Every argv the fake was run with, one line each.
    pub(crate) fn argv_log(&self) -> Vec<String> {
        std::fs::read_to_string(self.state("argv"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    /// `T3CODE_HOME` and `T3CODE_TELEMETRY_ENABLED` of every run, one line each.
    pub(crate) fn env_log(&self) -> Vec<String> {
        std::fs::read_to_string(self.state("env"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    pub(crate) fn set_pairing_create(&self, value: &serde_json::Value) {
        self.write("pairing-create.json", &value.to_string());
    }

    pub(crate) fn set_pairings(&self, value: &serde_json::Value) {
        self.write("pairing-list.json", &value.to_string());
    }

    pub(crate) fn set_sessions(&self, value: &serde_json::Value) {
        self.write("session-list.json", &value.to_string());
    }

    /// The session list the fake answers after its next session revoke.
    pub(crate) fn set_sessions_after_revoke(&self, value: &serde_json::Value) {
        self.write("session-list.after-revoke", &value.to_string());
    }

    pub(crate) fn set_connect(&self, value: &serde_json::Value) {
        self.write("connect-status.json", &value.to_string());
    }

    /// Makes `subcommand` print `stdout` and exit 0.
    /// Makes `subcommand` wait `seconds` before it answers.
    pub(crate) fn delay(&self, subcommand: &str, seconds: u32) {
        std::fs::write(
            self.state(&format!("{subcommand}.delay")),
            seconds.to_string(),
        )
        .unwrap();
    }

    pub(crate) fn answer(&self, subcommand: &str, stdout: &str) {
        self.write(&format!("{subcommand}.json"), stdout);
    }

    /// Makes `subcommand` (pairing-create, pairing-list, pairing-revoke,
    /// session-list, session-revoke, connect-status) print `stdout` and exit
    /// with `status`.
    pub(crate) fn fail(&self, subcommand: &str, status: i32, stdout: &str) {
        self.write(&format!("{subcommand}.exit"), &status.to_string());
        self.write(&format!("{subcommand}.out"), stdout);
    }
}

/// One session as `auth session list --json` prints it.
pub(crate) fn session(id: &str, label: Option<&str>, issued_at: &str) -> serde_json::Value {
    let mut client = serde_json::json!({"deviceType": "mobile", "os": "iOS"});
    if let Some(label) = label {
        client["label"] = serde_json::Value::String(label.to_owned());
    }
    serde_json::json!({
        "sessionId": id,
        "subject": "s",
        "role": "client",
        "method": "browser-session-cookie",
        "scopes": ["orchestration:read", "orchestration:operate"],
        "client": client,
        "issuedAt": issued_at,
        "expiresAt": "2027-01-07T10:00:00.000Z",
        "lastConnectedAt": null,
        "connected": false,
    })
}
