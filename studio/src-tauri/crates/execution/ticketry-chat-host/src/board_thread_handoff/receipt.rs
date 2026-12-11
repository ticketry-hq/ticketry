//! Installation-private source receipts. The desktop owns the data directory;
//! this lock orders atomic file claims and settlements within that process.

use std::{
    fs::File,
    path::{Path, PathBuf},
    sync::Mutex,
};

use serde::{Deserialize, Serialize};

use super::{
    borrowed_state, BoardThreadHandoff, BoardThreadHandoffOutcome, BoardThreadTransfer, Handoff,
};
use crate::{
    command_journal::digest,
    host_config::chat_host_dir,
    private_file::{read_if_present, write_private},
    remote_chat_view::valid_thread_id,
};

const STORAGE: &str = "Ticketry couldn’t save or read the source chat move receipt.";
const CHANGED: &str = "This chat move no longer matches its saved request.";
pub(super) static EDIT: Mutex<()> = Mutex::new(());

pub(super) struct Ledger {
    path: PathBuf,
}

#[derive(Clone, Deserialize, Serialize)]
pub(super) struct Entry {
    intent: BoardThreadHandoff,
    baseline_handoff_id: Option<String>,
    provider_handoff_id: Option<String>,
    pub(super) outcome: BoardThreadHandoffOutcome,
}

pub(super) enum Claim {
    Send(Entry),
    Existing(Entry),
}

impl Entry {
    pub(super) fn observes(
        &self,
        intent: &BoardThreadHandoff,
        handoff: &Handoff,
    ) -> Option<BoardThreadHandoffOutcome> {
        use BoardThreadHandoffOutcome::{Departed, Pending, Refused};
        if handoff.environment_id != intent.destination_environment_id
            || handoff.handoff_id.is_empty()
            || self.baseline_handoff_id.as_deref() == Some(&handoff.handoff_id)
            || self
                .provider_handoff_id
                .as_ref()
                .is_some_and(|id| *id != handoff.handoff_id)
            || handoff
                .project_id
                .as_ref()
                .is_some_and(|project| *project != intent.destination_project_id)
        {
            return None;
        }
        match handoff.state.as_str() {
            "pending" | "departing" => Some(Pending),
            "failed" => Some(Refused),
            "departed" => {
                let thread = handoff
                    .thread_id
                    .as_deref()
                    .filter(|id| valid_thread_id(id))?;
                Some(Departed(BoardThreadTransfer {
                    handoff_id: handoff.handoff_id.clone(),
                    destination_environment_id: handoff.environment_id.clone(),
                    destination_thread_id: thread.to_owned(),
                }))
            }
            _ => None,
        }
    }
}

impl Ledger {
    pub(super) fn new(data_directory: &Path, intent: &BoardThreadHandoff) -> Self {
        let name = digest(&[&intent.source_environment_id, &intent.source_thread_id]);
        Self {
            path: chat_host_dir(data_directory)
                .join("board-thread-handoffs")
                .join(format!("{name}.json")),
        }
    }

    pub(super) fn lookup(&self, intent: &BoardThreadHandoff) -> Result<Option<Entry>, String> {
        Ok(entry(&self.read()?, intent)?.cloned())
    }

    pub(super) fn claim(
        &self,
        intent: &BoardThreadHandoff,
        baseline_handoff_id: Option<String>,
    ) -> Result<Claim, String> {
        let _edit = EDIT.lock().map_err(|_| STORAGE)?;
        let mut entries = self.read()?;
        if let Some(saved) = entry(&entries, intent)? {
            return Ok(Claim::Existing(saved.clone()));
        }
        if entries
            .last()
            .is_some_and(|saved| saved.outcome != BoardThreadHandoffOutcome::Refused)
        {
            return Err("An earlier move of this source chat still owns its handoff.".into());
        }
        let saved = Entry {
            intent: intent.clone(),
            baseline_handoff_id,
            provider_handoff_id: None,
            outcome: BoardThreadHandoffOutcome::Pending,
        };
        entries.push(saved.clone());
        self.write(&entries)?;
        Ok(Claim::Send(saved))
    }

    pub(super) fn reconcile(
        &self,
        intent: &BoardThreadHandoff,
        saved: Entry,
        observed: Option<Option<Handoff>>,
        rejected: bool,
    ) -> Result<BoardThreadHandoffOutcome, String> {
        if let Some(Some(ref actual)) = observed {
            if let Some(outcome) = saved.observes(intent, actual) {
                return Ok(self
                    .save_observation(intent, Some(&actual.handoff_id), outcome)?
                    .outcome);
            }
        }
        // A typed refusal establishes a definitive result only when a new
        // projection confirms no attempt began. A lost reply never suffices.
        if rejected
            && saved.provider_handoff_id.is_none()
            && observed
                .as_ref()
                .is_some_and(|actual| match borrowed_state(actual) {
                    None => saved.baseline_handoff_id.is_none(),
                    Some(("failed", id)) => saved.baseline_handoff_id.as_deref() == Some(id),
                    _ => false,
                })
        {
            return Ok(self
                .save_observation(intent, None, BoardThreadHandoffOutcome::Refused)?
                .outcome);
        }
        Ok(BoardThreadHandoffOutcome::Pending)
    }

    pub(super) fn save_observation(
        &self,
        intent: &BoardThreadHandoff,
        handoff_id: Option<&str>,
        outcome: BoardThreadHandoffOutcome,
    ) -> Result<Entry, String> {
        let _edit = EDIT.lock().map_err(|_| STORAGE)?;
        let mut entries = self.read()?;
        let saved = entries
            .iter_mut()
            .find(|row| row.intent == *intent)
            .ok_or(CHANGED)?;
        if saved.outcome == BoardThreadHandoffOutcome::Pending
            && saved
                .provider_handoff_id
                .as_deref()
                .is_none_or(|id| Some(id) == handoff_id)
        {
            saved.provider_handoff_id = handoff_id.map(str::to_owned);
            saved.outcome = outcome;
        }
        let result = saved.clone();
        self.write(&entries)?;
        Ok(result)
    }

    fn read(&self) -> Result<Vec<Entry>, String> {
        read_if_present(&self.path)
            .map_err(|_| STORAGE.to_owned())?
            .map(|bytes| serde_json::from_slice(&bytes).map_err(|_| STORAGE.to_owned()))
            .transpose()
            .map(|entries| entries.unwrap_or_default())
    }

    fn write(&self, entries: &[Entry]) -> Result<(), String> {
        write_durable(&self.path, entries)
    }
}

pub(super) fn write_durable<T: Serialize + ?Sized>(path: &Path, value: &T) -> Result<(), String> {
    let bytes = serde_json::to_vec(value).map_err(|_| STORAGE)?;
    write_private(path, &bytes).map_err(|_| STORAGE)?;
    // Persist the rename and the first creation of the receipt directory
    // before releasing a first-send claim.
    let folder = path.parent().ok_or(STORAGE)?;
    File::open(folder)
        .and_then(|file| file.sync_all())
        .map_err(|_| STORAGE)?;
    let parent = folder.parent().ok_or(STORAGE)?;
    File::open(parent)
        .and_then(|file| file.sync_all())
        .map_err(|_| STORAGE)?;
    Ok(())
}

fn entry<'a>(
    entries: &'a [Entry],
    intent: &BoardThreadHandoff,
) -> Result<Option<&'a Entry>, String> {
    match entries
        .iter()
        .find(|saved| saved.intent.operation_id == intent.operation_id)
    {
        Some(saved) if saved.intent != *intent => Err(CHANGED.into()),
        other => Ok(other),
    }
}
