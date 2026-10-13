use super::{merge_identity::MergeIntent, merge_probe::MergeProbe};
use crate::{workspace::operations::ExternalObservation, worktree::create};
use serde_json::json;
use std::path::Path;
use ticketry_entities::worktree;

impl MergeProbe {
    pub(super) async fn observe_ref_only(
        &self,
        intent: &MergeIntent,
        row: &worktree::Model,
        repository: &Path,
    ) -> ExternalObservation {
        if !row.ephemeral
            || row.task_id != intent.task_id
            || row.branch != intent.source_branch
            || row.base_branch != intent.destination_branch
            || create::identity::repository_digest(repository) != intent.repository_digest
            || intent.action != "fast_forward"
        {
            return ExternalObservation::Uncertain {
                detail: "The retained run integration identity changed.".into(),
            };
        }
        let git = self.executor.status.git();
        let reference = format!("refs/heads/{}", intent.destination_branch);
        let current = match git
            .run(&["rev-parse", "--verify", &reference], repository)
            .await
        {
            Ok(output)
                if output.succeeded && !output.stdout_truncated && output.stdout_valid_utf8 =>
            {
                output.trimmed_stdout().to_owned()
            }
            _ => {
                return ExternalObservation::Uncertain {
                    detail: "The destination ref could not be observed.".into(),
                }
            }
        };
        if current == intent.destination_commit {
            return ExternalObservation::Absent;
        }
        match git
            .run(
                &[
                    "merge-base",
                    "--is-ancestor",
                    &intent.source_commit,
                    &current,
                ],
                repository,
            )
            .await
        {
            Ok(output) if output.succeeded => ExternalObservation::Applied {
                evidence: json!({"sourceCommit": intent.source_commit, "destinationBranch": intent.destination_branch}),
            },
            _ => ExternalObservation::Uncertain {
                detail: "The destination ref diverged from the recorded integration.".into(),
            },
        }
    }
}
