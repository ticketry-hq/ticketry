//! The app's behaviour against a fake Mac, over real HTTP.

mod calls;
mod documents;
mod fake_mac;
mod git_actions;
mod streams;

use std::time::Duration;

use tempfile::TempDir;

use crate::link_failure::{LinkFailure, LinkFailureCode};
use crate::mac_client::LinkLimits;
use crate::phone_session::PhoneSession;
use fake_mac::FakeMac;

/// Short enough to test a silent Mac, long enough for a busy computer.
const TEST_LIMITS: LinkLimits = LinkLimits {
    connect: Duration::from_secs(5),
    call: Duration::from_millis(600),
    git_action: Duration::from_millis(3_000),
    silence: Duration::from_millis(600),
};

struct Phone {
    session: PhoneSession,
    data: TempDir,
}

impl Phone {
    fn new() -> Self {
        let data = tempfile::tempdir().unwrap();
        let session = PhoneSession::open(data.path(), TEST_LIMITS);
        Self { session, data }
    }

    async fn paired(mac: &FakeMac) -> Self {
        let phone = Self::new();
        phone
            .session
            .pair(&mac.address, "ABCD-EFGH", "My phone")
            .await
            .unwrap();
        phone
    }
}

fn code_and_reason(failure: LinkFailure) -> (LinkFailureCode, Option<String>) {
    assert!(!failure.message.is_empty());
    (failure.code, failure.reason)
}
