//! Time authority for merge leases and per-turn budgets.
use chrono::{DateTime, Utc};

pub(crate) const MERGE_LEASE_SECONDS: i64 = 120;
pub(crate) const MERGE_RENEW_SECONDS: i64 = 30;
pub(crate) const MERGE_HOLD_SECONDS: i64 = 30 * 60;

/// Injectable time authority; tests can advance lease and hold deadlines exactly.
pub trait StagePipelineClock: Send + Sync {
    fn now(&self) -> DateTime<Utc>;
}

pub(crate) struct SystemClock;
impl StagePipelineClock for SystemClock {
    fn now(&self) -> DateTime<Utc> {
        Utc::now()
    }
}
