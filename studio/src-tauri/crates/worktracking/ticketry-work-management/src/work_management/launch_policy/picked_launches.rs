//! What the desktop knows that launch policy cannot: whether a chosen account
//! and model can run now, and how to start a run on another Mac.
//!
//! An automatic start with a saved choice asks here before its decision is
//! recorded. One that cannot run waits, with the reason, instead of running
//! on another model or Mac.

use std::sync::{Arc, RwLock};

use super::{LaunchPolicyDecision, LaunchPolicyError};

pub const MODEL_UNAVAILABLE: &str = "launch_model_unavailable";
pub const MAC_UNAVAILABLE: &str = "launch_mac_unavailable";

/// Why a chosen launch cannot run now, in words for the person.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PickUnavailable {
    Model(String),
    Mac(String),
}

impl From<PickUnavailable> for LaunchPolicyError {
    fn from(unavailable: PickUnavailable) -> Self {
        match unavailable {
            PickUnavailable::Model(message) => Self::rejected(MODEL_UNAVAILABLE, message),
            PickUnavailable::Mac(message) => Self::rejected(MAC_UNAVAILABLE, message),
        }
    }
}

/// The run another Mac started.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StartedOnMac {
    pub agent_run_id: String,
}

/// Why another Mac did not start the run.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum NotStartedOnMac {
    /// It could not be asked, or is not ready yet; asking again is safe.
    AskAgain(String),
    /// It refused, with its stable code.
    Refused { code: String, message: String },
}

#[async_trait::async_trait]
pub trait PickedLaunches: Send + Sync {
    /// Whether the decision's account, model and Mac can take it now.
    async fn check(&self, decision: &LaunchPolicyDecision) -> Result<(), PickUnavailable>;

    /// Starts the decision on `decision.run_on_mac`. The decision is the
    /// request's identity, so asking twice starts one run.
    async fn start_on_mac(
        &self,
        decision: &LaunchPolicyDecision,
    ) -> Result<StartedOnMac, NotStartedOnMac>;
}

/// The desktop's implementation, installed after the resolver is built.
#[derive(Clone, Default)]
pub struct PickedLaunchSlot(Arc<RwLock<Option<Arc<dyn PickedLaunches>>>>);

impl PickedLaunchSlot {
    pub fn install(&self, launches: Arc<dyn PickedLaunches>) {
        *self.0.write().expect("picked launch lock") = Some(launches);
    }

    pub fn installed(&self) -> Option<Arc<dyn PickedLaunches>> {
        self.0.read().expect("picked launch lock").clone()
    }

    /// Checks a decision that chose its model or Mac; any other passes.
    pub(super) async fn check(
        &self,
        decision: &LaunchPolicyDecision,
    ) -> Result<(), LaunchPolicyError> {
        if !decision.picked && decision.run_on_mac.is_none() {
            return Ok(());
        }
        match self.installed() {
            Some(launches) => launches.check(decision).await.map_err(Into::into),
            None if decision.run_on_mac.is_some() => Err(PickUnavailable::Mac(
                "This ticket is set to run on another Mac, which cannot be reached from here."
                    .into(),
            )
            .into()),
            None => Ok(()),
        }
    }
}
