//! Which requests act on a checkout, and so may take the Mac minutes.

use serde::Deserialize;

/// By operation name, as the page sends them.
const GIT_ACTIONS: [&str; 17] = [
    "WorktreeCommit",
    "WorktreeCommitPush",
    "WorktreePush",
    "WorktreeCreatePullRequest",
    "WorktreeReplacePullRequest",
    "WorktreeFollowUpPullRequest",
    "WorktreeMergePreparation",
    "WorktreeMerge",
    "WorktreeMergeFinish",
    "WorktreeMergeAbort",
    "WorktreeCleanup",
    "WorktreeCreate",
    "WorktreeDiscard",
    "ModuleCheckoutCommit",
    "ModuleCheckoutCommitPush",
    "ModuleCheckoutPush",
    "ModuleCheckoutCreatePullRequest",
];

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Named {
    operation_name: Option<String>,
}

pub(crate) fn is_git_action(graphql_request: &str) -> bool {
    serde_json::from_str::<Named>(graphql_request)
        .ok()
        .and_then(|request| request.operation_name)
        .is_some_and(|name| GIT_ACTIONS.contains(&name.as_str()))
}
