//! What a thread did, read from its T3 projection: its runs (status and
//! interval), the tools it called (with the server each came from) and the
//! agent's text. Tool output is omitted from the projection; [`outputs`]
//! fetches it item by item.

use std::time::Duration;

use serde_json::{json, Value};

use super::t3_client::T3Client;

const SETTLED: [&str; 4] = ["completed", "failed", "interrupted", "cancelled"];

#[derive(Clone, Debug)]
pub struct ToolItem {
    pub id: String,
    pub name: String,
    /// `toolSource.key`, such as `mcp:ticketry-r1`.
    pub source: String,
    pub run_id: String,
}

#[derive(Clone, Debug)]
pub struct RunRecord {
    pub id: String,
    pub status: String,
    pub started_at: Option<String>,
    pub completed_at: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Transcript {
    pub runs: Vec<RunRecord>,
    pub tools: Vec<ToolItem>,
    /// The agent's text, joined.
    pub text: String,
}

fn text_of(value: &Value) -> Option<String> {
    value.as_str().map(str::to_owned)
}

impl Transcript {
    pub fn read(projection: &Value) -> Self {
        let projection = projection.get("projection").unwrap_or(projection);
        let runs = projection["runs"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|run| RunRecord {
                id: run["id"].as_str().unwrap_or("?").to_owned(),
                status: run["status"].as_str().unwrap_or("?").to_owned(),
                started_at: text_of(&run["startedAt"]),
                completed_at: text_of(&run["completedAt"]),
            })
            .collect();
        let mut tools = Vec::new();
        let mut text = String::new();
        for item in projection["turnItems"].as_array().into_iter().flatten() {
            match item["type"].as_str() {
                Some("dynamic_tool") => tools.push(ToolItem {
                    id: item["id"].as_str().unwrap_or("").to_owned(),
                    name: item["toolName"].as_str().unwrap_or("").to_owned(),
                    source: item["toolSource"]["key"].as_str().unwrap_or("").to_owned(),
                    run_id: item["runId"].as_str().unwrap_or("").to_owned(),
                }),
                Some("assistant_message") => {
                    if let Some(chunk) = item["text"].as_str() {
                        text.push_str(chunk);
                        text.push('\n');
                    }
                }
                _ => {}
            }
        }
        Self { runs, tools, text }
    }

    pub fn run_statuses(&self) -> Vec<String> {
        self.runs.iter().map(|run| run.status.clone()).collect()
    }

    pub fn tool_names(&self) -> Vec<String> {
        self.tools.iter().map(|tool| tool.name.clone()).collect()
    }

    /// Every tool item called through `server`, in either provider's
    /// spelling (Claude `mcp__<server>__<tool>`, Codex `<server>.<tool>`).
    pub fn through(&self, server: &str) -> Vec<&ToolItem> {
        self.tools
            .iter()
            .filter(|tool| {
                tool.source == format!("mcp:{server}")
                    || tool.name.starts_with(&format!("mcp__{server}__"))
                    || tool.name.starts_with(&format!("{server}."))
            })
            .collect()
    }

    /// The tool items of runs after the first `skip` runs.
    pub fn after_runs(&self, skip: usize) -> Transcript {
        let later: Vec<String> = self
            .runs
            .iter()
            .skip(skip)
            .map(|run| run.id.clone())
            .collect();
        Transcript {
            runs: self.runs.iter().skip(skip).cloned().collect(),
            tools: self
                .tools
                .iter()
                .filter(|tool| later.contains(&tool.run_id))
                .cloned()
                .collect(),
            text: self.text.clone(),
        }
    }

    pub fn settled(&self, runs: usize) -> bool {
        self.runs.len() >= runs
            && self
                .runs
                .iter()
                .all(|run| SETTLED.contains(&run.status.as_str()))
    }

    /// The runs' intervals, for the evidence.
    pub fn intervals(&self) -> Value {
        json!(self
            .runs
            .iter()
            .map(
                |run| json!({"status": run.status, "started": run.started_at,
                              "completed": run.completed_at})
            )
            .collect::<Vec<_>>())
    }
}

/// `output` without spaces, newlines or escapes, for matching JSON fields.
pub fn squash(output: &str) -> String {
    output.replace(['\\', ' ', '\n'], "")
}

/// Whether the first run of `a` and of `b` were active at the same moment.
pub fn overlapped(a: &Transcript, b: &Transcript) -> bool {
    let (Some(a), Some(b)) = (a.runs.first(), b.runs.first()) else {
        return false;
    };
    match (
        &a.started_at,
        &a.completed_at,
        &b.started_at,
        &b.completed_at,
    ) {
        (Some(a_start), Some(a_end), Some(b_start), Some(b_end)) => {
            a_start < b_end && b_start < a_end
        }
        _ => false,
    }
}

/// Waits until the thread holds `runs` T3 runs and every one has settled.
pub async fn wait_settled(
    t3: &T3Client,
    thread_id: &str,
    runs: usize,
    limit: Duration,
) -> Transcript {
    let deadline = tokio::time::Instant::now() + limit;
    loop {
        let transcript = Transcript::read(&t3.thread(thread_id).await);
        if transcript.settled(runs) || tokio::time::Instant::now() >= deadline {
            return transcript;
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}

/// Each item's name and output, redacted and cut to 600 characters.
pub async fn outputs(t3: &T3Client, thread_id: &str, items: &[&ToolItem]) -> Vec<(String, String)> {
    let mut answers = Vec::new();
    for item in items {
        let full = t3.turn_item(thread_id, &item.id).await;
        let output = match &full["output"] {
            Value::String(text) => text.clone(),
            Value::Null => String::new(),
            other => other.to_string(),
        };
        let output: String = t3.redact(&output).chars().take(600).collect();
        answers.push((item.name.clone(), output));
    }
    answers
}
