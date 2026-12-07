//! Whether a sidecar left from an earlier session can be adopted.
//!
//! T3 writes `<T3CODE_HOME>/userdata/server-runtime.json` (`{version, pid,
//! host, port, origin, startedAt, serverVersion, …}`) and holds an ownership
//! lock on the home, so a second server on the same home exits 78. A record
//! is adopted only when its pid is alive, it names this profile's port, the
//! port answers the environment descriptor, and the descriptor passes the pin.
//!
//! A live server that answers but fails the pin is never adopted and never
//! spawned over: it is reported as a version mismatch. Only a missing record,
//! a dead pid, another port or a port that does not answer leads to a spawn.

use std::path::Path;

use serde::Deserialize;

use crate::host_config::ChatHostConfig;
use crate::pin::{fetch_environment, EnvironmentDescriptor, T3_PIN};
use crate::sidecar_process::pid_alive;

/// The fields of `server-runtime.json` this crate reads. Unknown fields are
/// ignored.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub(crate) struct RuntimeRecord {
    pub(crate) pid: u32,
    pub(crate) port: u16,
}

/// Why a fresh sidecar is needed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SpawnReason {
    NoRecord,
    DeadPid,
    OtherPort,
    NotAnswering,
    /// Something answers on the port, but not with this home's environment.
    OtherServer,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum AdoptDecision {
    Adopt {
        pid: u32,
        descriptor: EnvironmentDescriptor,
    },
    Spawn(SpawnReason),
    VersionMismatch {
        found: String,
        expected: String,
    },
}

pub(crate) fn read_runtime_record(path: &Path) -> Option<RuntimeRecord> {
    let text = std::fs::read(path).ok()?;
    serde_json::from_slice(&text).ok()
}

fn read_environment_id(home: &Path) -> Option<String> {
    let text = std::fs::read_to_string(home.join("userdata").join("environment-id")).ok()?;
    let id = text.trim();
    (!id.is_empty()).then(|| id.to_owned())
}

/// The pure decision over what was observed.
pub(crate) fn decide(
    record: Option<&RuntimeRecord>,
    configured_port: u16,
    alive: bool,
    descriptor: Option<&EnvironmentDescriptor>,
    home_environment_id: Option<&str>,
) -> AdoptDecision {
    let Some(record) = record else {
        return AdoptDecision::Spawn(SpawnReason::NoRecord);
    };
    if !alive {
        return AdoptDecision::Spawn(SpawnReason::DeadPid);
    }
    if record.port != configured_port {
        return AdoptDecision::Spawn(SpawnReason::OtherPort);
    }
    let Some(descriptor) = descriptor else {
        return AdoptDecision::Spawn(SpawnReason::NotAnswering);
    };
    if home_environment_id.is_some_and(|id| id != descriptor.environment_id) {
        return AdoptDecision::Spawn(SpawnReason::OtherServer);
    }
    match T3_PIN.check(descriptor) {
        Ok(()) => AdoptDecision::Adopt {
            pid: record.pid,
            descriptor: descriptor.clone(),
        },
        Err(mismatch) => AdoptDecision::VersionMismatch {
            found: mismatch.found,
            expected: mismatch.expected,
        },
    }
}

/// Reads the record, checks the pid and asks the port once.
pub(crate) async fn assess(config: &ChatHostConfig) -> AdoptDecision {
    let record = read_runtime_record(&config.runtime_record_path());
    let alive = record.as_ref().is_some_and(|record| pid_alive(record.pid));
    let descriptor = match &record {
        Some(record) if alive && record.port == config.port() => {
            fetch_environment(&config.origin(), config.timing.descriptor_timeout).await
        }
        _ => None,
    };
    decide(
        record.as_ref(),
        config.port(),
        alive,
        descriptor.as_ref(),
        read_environment_id(&config.t3_home()).as_deref(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{write_runtime_record, FakeServer, FakeT3};

    fn descriptor(version: &str, environment: &str) -> EnvironmentDescriptor {
        EnvironmentDescriptor {
            environment_id: environment.to_owned(),
            server_version: version.to_owned(),
            orchestration_protocol_version: 2,
            database_migration: 130,
        }
    }

    #[test]
    fn the_decision_table() {
        let record = RuntimeRecord {
            pid: 42,
            port: 47830,
        };
        let pinned = descriptor("0.1.14", "env");
        let newer = descriptor("0.1.15", "env");
        let spawn = AdoptDecision::Spawn;
        type Row<'a> = (
            Option<&'a RuntimeRecord>,
            bool,
            Option<&'a EnvironmentDescriptor>,
            Option<&'a str>,
            AdoptDecision,
        );
        let rows: [Row<'_>; 8] = [
            (None, false, None, None, spawn(SpawnReason::NoRecord)),
            (
                Some(&record),
                false,
                Some(&pinned),
                None,
                spawn(SpawnReason::DeadPid),
            ),
            (
                Some(&record),
                true,
                None,
                None,
                spawn(SpawnReason::NotAnswering),
            ),
            (
                Some(&record),
                true,
                Some(&pinned),
                Some("other"),
                spawn(SpawnReason::OtherServer),
            ),
            (
                Some(&record),
                true,
                Some(&pinned),
                None,
                AdoptDecision::Adopt {
                    pid: 42,
                    descriptor: pinned.clone(),
                },
            ),
            (
                Some(&record),
                true,
                Some(&pinned),
                Some("env"),
                AdoptDecision::Adopt {
                    pid: 42,
                    descriptor: pinned.clone(),
                },
            ),
            (
                Some(&record),
                true,
                Some(&newer),
                None,
                AdoptDecision::VersionMismatch {
                    found: "0.1.15".into(),
                    expected: "0.1.14".into(),
                },
            ),
            (
                Some(&RuntimeRecord { pid: 42, port: 1 }),
                true,
                Some(&pinned),
                None,
                spawn(SpawnReason::OtherPort),
            ),
        ];
        for (index, (record, alive, descriptor, environment, expected)) in
            rows.into_iter().enumerate()
        {
            assert_eq!(
                decide(record, 47830, alive, descriptor, environment),
                expected,
                "row {index}"
            );
        }
    }

    #[test]
    fn the_recorded_record_reads_permissively() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("server-runtime.json");
        std::fs::write(
            &path,
            r#"{"version":1,"pid":75731,"host":"127.0.0.1","port":47313,
            "origin":"http://127.0.0.1:47313","startedAt":"x","serverVersion":"0.1.14",
            "managedPolicy":null,"ownerId":"o"}"#,
        )
        .unwrap();
        assert_eq!(
            read_runtime_record(&path),
            Some(RuntimeRecord {
                pid: 75731,
                port: 47313
            })
        );
        std::fs::write(&path, "not json").unwrap();
        assert_eq!(read_runtime_record(&path), None);
    }

    #[tokio::test]
    async fn a_live_answering_pinned_server_is_adopted() {
        let server = FakeServer::start().await;
        let fake = FakeT3::new();
        let config = fake.config(server.port());
        write_runtime_record(&config, std::process::id(), server.port());
        assert!(matches!(assess(&config).await, AdoptDecision::Adopt { .. }));
    }

    #[tokio::test]
    async fn a_live_answering_mismatched_server_is_a_version_mismatch() {
        let server = FakeServer::start().await;
        server.set_version("0.1.15");
        let fake = FakeT3::new();
        let config = fake.config(server.port());
        write_runtime_record(&config, std::process::id(), server.port());
        assert_eq!(
            assess(&config).await,
            AdoptDecision::VersionMismatch {
                found: "0.1.15".into(),
                expected: "0.1.14".into()
            }
        );
    }

    #[tokio::test]
    async fn no_record_means_spawn() {
        let fake = FakeT3::new();
        assert_eq!(
            assess(&fake.config(9)).await,
            AdoptDecision::Spawn(SpawnReason::NoRecord)
        );
    }

    /// Read-only: decides over a live T3 home without issuing anything.
    /// `TICKETRY_T3_LIVE_ADOPT_HOME=<scratch T3 home> cargo test -p
    /// ticketry-chat-host live_adoption -- --ignored`
    #[tokio::test]
    #[ignore = "needs a running pinned t3; set TICKETRY_T3_LIVE_ADOPT_HOME"]
    async fn live_adoption_decision_over_a_running_home() {
        let Some(home) = std::env::var_os("TICKETRY_T3_LIVE_ADOPT_HOME") else {
            return;
        };
        let home = std::path::PathBuf::from(home);
        assert!(!home.ends_with(".t3"), "never the real ~/.t3");
        let record = read_runtime_record(&home.join("userdata").join("server-runtime.json"))
            .expect("a runtime record");
        let alive = pid_alive(record.pid);
        let origin = format!("http://127.0.0.1:{}", record.port);
        let descriptor = fetch_environment(&origin, std::time::Duration::from_secs(2)).await;
        let decision = decide(
            Some(&record),
            record.port,
            alive,
            descriptor.as_ref(),
            read_environment_id(&home).as_deref(),
        );
        eprintln!("live adoption decision: {decision:?}");
        assert!(
            matches!(decision, AdoptDecision::Adopt { .. }),
            "{decision:?}"
        );
    }
}
