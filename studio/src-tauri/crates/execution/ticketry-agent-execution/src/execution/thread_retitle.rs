//! A ticket's live chat threads follow its workflow state (CDN-3650).
//!
//! Every committed state change records a transition occurrence. Each
//! automation pass reads the newest page of them. For every Work Item with
//! an occurrence not handled yet, it asks the chat host to rename each of
//! the item's live chat runs to `KEY · Name · State`, built by the one
//! title builder from the Work Item as it stands now, so a ticket renamed
//! since launch is picked up here. A move that launches nothing commits an
//! occurrence as a handoff does, so both rename; a Run press commits none
//! and renames nothing. Ended runs and plain Conversations are not live
//! task runs and are left alone.
//!
//! The pass runs before the pass's deliveries, so a handoff's rename is
//! requested before its prompt, but each rename is spawned and nothing
//! waits on it. A rename is best-effort: the host logs a failure, and it
//! changes no decision, attempt, delivery or transition. A lost rename is
//! repaired by the item's next transition. A run's renames are sent one at
//! a time and the latest title asked for wins, so quick successive moves
//! against a slow chat server cannot leave an older state in the title
//! (CDN-3654; see [`super::thread_retitle_sends`]).
//!
//! Handled occurrences are kept in memory, pruned to the page just read:
//! an occurrence that has left the newest page cannot return to it.
//! Nothing is marked while no chat host is Ready, so renames wait for the
//! host instead of failing.
//!
//! Only occurrences committed since the service was built rename. One
//! committed before it is treated as handled, so a restart renames nothing
//! by itself: a title set by hand in T3, a thread named in an older format,
//! and a ticket renamed without a move all keep their thread's title until
//! the item's next transition. `committed_at` is UTC at whole seconds, so
//! the start is truncated to its second and an occurrence in that second
//! counts as new. A rename still pending at quit, because no host was Ready
//! or a thread create was awaited, is dropped; the next transition repairs
//! it.
//!
//! A launching run names its thread before the host has created it
//! (CDN-3652). A rename then would reach no thread, and the create would
//! land later with the launch's title. So a run whose thread the host still
//! awaits is not renamed, nor are the item's other live runs, and the
//! item's occurrences stay unhandled: the first pass after every create is
//! accepted renames them all once, to the state the item has then. A create
//! still pending when its occurrences leave the newest page is not renamed
//! until the item moves again.

use std::collections::{BTreeSet, HashSet};
use std::sync::{Arc, Mutex};

use chrono::{NaiveDateTime, SubsecRound, Utc};
use sea_orm::{DatabaseConnection, DbErr, EntityTrait, QueryOrder, QuerySelect};
use ticketry_entities::{issue, project, state, transition_occurrence};
use ticketry_launch::{ticket_thread_title, ChatHostSlot};

use super::live_session_prompt_delivery::live_chat_runs;
use super::thread_retitle_sends::RetitleSends;

/// The newest occurrences each pass reads. Fixed here, not taken from the
/// caller's batch size, because the handled set is pruned to this page: a
/// smaller page would forget handled occurrences and rename them again.
const PAGE: u64 = 128;

/// What one pass asked for.
#[derive(Debug, Default)]
pub(crate) struct RetitlePass {
    /// The runs whose threads were asked to be renamed.
    pub renamed: Vec<String>,
    /// Work Items that could not be read; their occurrences stay unhandled.
    pub failures: Vec<String>,
    /// The runs whose threads the host has not created yet; their Work
    /// Items' occurrences stay unhandled.
    pub awaiting: Vec<String>,
}

/// The occurrences already handled; clones share them.
#[derive(Clone)]
pub(crate) struct ThreadRetitles {
    handled: Arc<Mutex<HashSet<String>>>,
    /// The second this was built in, UTC. Occurrences committed before it
    /// are handled already.
    started: NaiveDateTime,
    /// Each run's rename in flight and the title held behind it.
    sends: RetitleSends,
}

impl Default for ThreadRetitles {
    fn default() -> Self {
        Self {
            handled: Arc::default(),
            started: Utc::now().naive_utc().trunc_subsecs(0),
            sends: RetitleSends::default(),
        }
    }
}

impl ThreadRetitles {
    /// Renames the live chat threads of each Work Item that moved since the
    /// last pass, reading the newest [`PAGE`] occurrences.
    pub(crate) async fn request(
        &self,
        database: &DatabaseConnection,
        chat: &ChatHostSlot,
    ) -> RetitlePass {
        let mut pass = RetitlePass::default();
        let Ok(host) = chat.ready_host() else {
            return pass;
        };
        let page = match transition_occurrence::Entity::find()
            .order_by_desc(transition_occurrence::Column::CommittedAt)
            .order_by_desc(transition_occurrence::Column::OccurrenceId)
            .limit(PAGE)
            .all(database)
            .await
        {
            Ok(page) => page,
            Err(error) => {
                pass.failures.push(format!(
                    "thread renames could not read transitions: {error}"
                ));
                return pass;
            }
        };
        let fresh = {
            let handled = self.handled.lock().expect("thread retitles poisoned");
            page.iter()
                .filter(|occurrence| {
                    occurrence.committed_at >= self.started
                        && !handled.contains(&occurrence.occurrence_id)
                })
                .collect::<Vec<_>>()
        };
        let items = fresh
            .iter()
            .map(|occurrence| occurrence.issue_id.as_str())
            .collect::<BTreeSet<_>>();
        let mut unhandled = HashSet::new();
        for item in items {
            let titles = match live_titles(database, item).await {
                Ok(titles) => titles,
                Err(error) => {
                    unhandled.insert(item);
                    pass.failures.push(format!(
                        "thread renames could not read work item {item}: {error}"
                    ));
                    continue;
                }
            };
            // Every run of the item waits while any one's thread is not
            // created, so no run is renamed again on each pass meanwhile.
            let mut deferred = false;
            for (agent_run_id, _) in &titles {
                match host.awaits_thread(agent_run_id).await {
                    Ok(false) => {}
                    Ok(true) => {
                        deferred = true;
                        pass.awaiting.push(agent_run_id.clone());
                    }
                    Err(error) => {
                        deferred = true;
                        pass.failures.push(format!(
                            "thread renames could not read run {agent_run_id}: {error}"
                        ));
                    }
                }
            }
            if deferred {
                unhandled.insert(item);
                continue;
            }
            for (agent_run_id, title) in titles {
                pass.renamed.push(agent_run_id.clone());
                self.sends.send(host.clone(), agent_run_id, title);
            }
        }
        let mut handled = self.handled.lock().expect("thread retitles poisoned");
        let on_page = page
            .iter()
            .map(|occurrence| occurrence.occurrence_id.as_str())
            .collect::<HashSet<_>>();
        handled.retain(|id| on_page.contains(id.as_str()));
        handled.extend(
            fresh
                .iter()
                .filter(|occurrence| !unhandled.contains(occurrence.issue_id.as_str()))
                .map(|occurrence| occurrence.occurrence_id.clone()),
        );
        pass
    }
}

/// Each live chat run of `work_item_id`, with the title its thread should
/// carry now: the item's key, name and current state.
async fn live_titles(
    database: &DatabaseConnection,
    work_item_id: &str,
) -> Result<Vec<(String, String)>, DbErr> {
    let runs = live_chat_runs(database, work_item_id).await?;
    if runs.is_empty() {
        return Ok(Vec::new());
    }
    let Some(item) = issue::Entity::find_by_id(work_item_id)
        .one(database)
        .await?
    else {
        return Ok(Vec::new());
    };
    let slug = project::Entity::find_by_id(&item.project_id)
        .one(database)
        .await?
        .map(|project| project.slug)
        .unwrap_or_default();
    let state_name = match &item.state_id {
        Some(state_id) => state::Entity::find_by_id(state_id)
            .one(database)
            .await?
            .map(|state| state.name)
            .unwrap_or_default(),
        None => String::new(),
    };
    let title = ticket_thread_title(
        &format!("{slug}-{}", item.sequence_id),
        &item.name,
        &state_name,
    );
    Ok(runs
        .into_iter()
        .map(|run| (run.id, title.clone()))
        .collect())
}
