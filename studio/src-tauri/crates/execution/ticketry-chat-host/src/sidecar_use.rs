//! Whether anything uses the running sidecar.
//!
//! The sidecar may rest only when every check says it is unused, and a check
//! that cannot be made counts as use. Cheap checks run first; the one that
//! starts a `t3` process runs last, and only when all others passed.

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use tokio::process::Command;
use tokio::time::Instant;

use crate::host_config::{ChatHostConfig, RestTiming};
use crate::owed_chat_work::owes_chat_work;
use crate::sidecar_process::executable_of;
use crate::t3_connect_status::read_connect_status;
use crate::t3_store_activity::store_is_quiet;

/// T3's own helper, always beside a running server.
const RESOURCE_MONITOR: &str = "t3-resource-monitor";
const LSOF_LIMIT: Duration = Duration::from_secs(5);
/// How long a home linked to T3 Connect is taken to stay linked.
const LINKED_FOR: Duration = Duration::from_secs(10 * 60);

/// Follows one sidecar through its rests and says when it has been unused long
/// enough. Just after a bring-up it checks at every call, so that a sidecar
/// started only because Ticketry was started rests soon.
pub(crate) struct UseWatch {
    timing: RestTiming,
    just_up_until: Option<Instant>,
    unused_since: Option<Instant>,
    next_check: Instant,
    linked_until: Option<Instant>,
}

impl UseWatch {
    pub(crate) fn new(timing: RestTiming) -> Self {
        let now = Instant::now();
        Self {
            timing,
            just_up_until: Some(now + timing.unused_for),
            unused_since: None,
            next_check: now,
            linked_until: None,
        }
    }

    /// The sidecar runs again because something used it.
    pub(crate) fn woken(&mut self) {
        self.just_up_until = None;
        self.unused_since = None;
        self.next_check = Instant::now() + self.timing.check_every;
    }

    /// Checks when a check is due. True once every check found `pid` unused
    /// for `unused_for`, or for `unneeded_for` just after a bring-up.
    pub(crate) async fn unused_long_enough(
        &mut self,
        config: &ChatHostConfig,
        pid: u32,
        environment_id: &str,
    ) -> bool {
        let now = Instant::now();
        if now < self.next_check || self.linked_until.is_some_and(|until| now < until) {
            return false;
        }
        let just_up = self.just_up_until.is_some_and(|until| now < until);
        let (next_check, unused_for) = if just_up {
            (now, self.timing.unneeded_for)
        } else {
            (now + self.timing.check_every, self.timing.unused_for)
        };
        self.next_check = next_check;
        if is_used(config, pid, environment_id).await {
            self.unused_since = None;
            return false;
        }
        let since = *self.unused_since.get_or_insert(now);
        if now.duration_since(since) < unused_for {
            return false;
        }
        if reachable_through_connect(config).await {
            self.unused_since = None;
            self.linked_until = Some(Instant::now() + LINKED_FOR);
            return false;
        }
        true
    }
}

async fn is_used(config: &ChatHostConfig, pid: u32, environment_id: &str) -> bool {
    // Without the run store nobody can say what is owed.
    let Some(runs) = config.run_store() else {
        return true;
    };
    has_working_children(pid)
        || has_callers(pid, config.port()).await
        || !matches!(owes_chat_work(runs, environment_id).await, Ok(false))
        || !store_is_quiet(&config.t3_home()).await
}

/// Agents, terminals, scripts and previews all run as T3's child processes.
#[cfg(target_os = "macos")]
fn has_working_children(pid: u32) -> bool {
    let Ok(parent) = libc::pid_t::try_from(pid) else {
        return true;
    };
    let mut children = [0 as libc::pid_t; 64];
    let size = libc::c_int::try_from(std::mem::size_of_val(&children)).unwrap_or(0);
    // SAFETY: the buffer is writable for `size` bytes.
    let found = unsafe { libc::proc_listchildpids(parent, children.as_mut_ptr().cast(), size) };
    let Ok(found) = usize::try_from(found) else {
        return true;
    };
    children.iter().take(found).any(|child| {
        !u32::try_from(*child)
            .ok()
            .and_then(executable_of)
            .is_some_and(|path| is_resource_monitor(&path))
    })
}

#[cfg(not(target_os = "macos"))]
fn has_working_children(_pid: u32) -> bool {
    true
}

fn is_resource_monitor(executable: &Path) -> bool {
    executable
        .file_name()
        .is_some_and(|name| name == RESOURCE_MONITOR)
}

/// Whether anyone is connected to the sidecar: an open chat view, a phone, or
/// a call from this process.
pub(crate) async fn has_callers(pid: u32, port: u16) -> bool {
    let output = Command::new("/usr/sbin/lsof")
        .args(["-nP", "-a", "-t", "-sTCP:ESTABLISHED"])
        .arg(format!("-p{pid}"))
        .arg(format!("-iTCP@127.0.0.1:{port}"))
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .output();
    match tokio::time::timeout(LSOF_LIMIT, output).await {
        // lsof exits 1 both when nothing matches and when it fails.
        Ok(Ok(output)) => !output.stdout.is_empty(),
        _ => true,
    }
}

/// A home linked to T3 Connect is reached through a connection T3 itself
/// opens, so it cannot be woken from outside.
async fn reachable_through_connect(config: &ChatHostConfig) -> bool {
    !matches!(read_connect_status(config).await, Ok(status) if !status.linked)
}

#[cfg(test)]
mod tests {
    use tokio::net::{TcpListener, TcpStream};

    use super::*;

    #[tokio::test]
    async fn a_connection_to_the_port_is_a_caller_until_it_closes() {
        let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = server.local_addr().unwrap();
        let own = std::process::id();
        assert!(
            !has_callers(own, address.port()).await,
            "listening is not use"
        );
        let caller = TcpStream::connect(address).await.unwrap();
        let (accepted, _) = server.accept().await.unwrap();
        assert!(has_callers(own, address.port()).await);
        drop((caller, accepted));
        assert!(!has_callers(own, address.port()).await);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_child_process_is_work_unless_it_is_the_resource_monitor() {
        let mut parent = std::process::Command::new("/bin/sh")
            .args(["-c", "/bin/sleep 30 & wait"])
            .spawn()
            .unwrap();
        let pid = parent.id();
        let working = (0..100).any(|_| {
            std::thread::sleep(Duration::from_millis(20));
            has_working_children(pid)
        });
        parent.kill().unwrap();
        parent.wait().unwrap();
        assert!(working);
        assert!(is_resource_monitor(Path::new(
            "/x/darwin-arm64/t3-resource-monitor"
        )));
        assert!(!is_resource_monitor(Path::new("/x/claude")));
    }
}
