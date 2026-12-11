//! Durable advancement of dependency-graph campaigns, launch decisions and
//! stage pipelines, including ending local runs when their tickets close.

mod closed_tickets;
mod runtime;
mod service;
mod types;

pub use runtime::{
    ExecutionReconciliationConfig, ExecutionReconciliationError, ExecutionReconciliationRuntime,
};
pub use service::ExecutionReconciliationService;
pub use types::{ExecutionReconciliationReport, RootReconciliation};
