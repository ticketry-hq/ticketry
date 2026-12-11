use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphAccess {
    project_id: String,
    authorized_root_ids: Option<HashSet<String>>,
}

impl GraphAccess {
    pub fn project(project_id: impl Into<String>) -> Self {
        Self {
            project_id: compact_id(project_id.into()),
            authorized_root_ids: None,
        }
    }

    pub fn caller_roots(
        project_id: impl Into<String>,
        root_ids: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        Self {
            project_id: compact_id(project_id.into()),
            authorized_root_ids: Some(
                root_ids
                    .into_iter()
                    .map(|root_id| compact_id(root_id.into()))
                    .collect(),
            ),
        }
    }

    pub fn allows(&self, project_id: &str, root_id: &str) -> bool {
        self.project_id == project_id
            && self
                .authorized_root_ids
                .as_ref()
                .is_none_or(|roots| roots.contains(root_id))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DependencyGraphNode {
    pub id: String,
    pub state: String,
    pub parent_id: Option<String>,
    pub blocked_by: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DependencyGraph {
    pub root_id: String,
    pub nodes: Vec<DependencyGraphNode>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkItemFact {
    pub id: String,
    pub sequence_id: Option<ticketry_entities::TicketNumber>,
    pub state_name: Option<String>,
    pub state_group: Option<String>,
    pub is_archived: bool,
    pub has_unintegrated_run_worktree: bool,
}

impl WorkItemFact {
    pub fn is_satisfied(&self) -> bool {
        !self.has_unintegrated_run_worktree && self.workflow_is_satisfied()
    }

    pub(crate) fn workflow_is_satisfied(&self) -> bool {
        self.is_archived
            || self
                .state_group
                .as_deref()
                .is_some_and(ticketry_work_management::is_closed_state_group)
            || self.state_name.as_deref() == Some("Review")
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChildSchedulingFacts {
    pub child: WorkItemFact,
    pub blockers: Vec<WorkItemFact>,
    pub has_campaign_claim: bool,
    pub has_live_work: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExecutionMode {
    Parallel,
    Serial,
}

pub fn compact_id(value: String) -> String {
    uuid::Uuid::parse_str(&value)
        .map(|identifier| identifier.simple().to_string())
        .unwrap_or(value)
}
