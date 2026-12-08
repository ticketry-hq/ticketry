use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

use super::*;
use ticketry_terminal::DeliveryTimings;

/// A pane that echoes everything pasted into it below a ready composer, so
/// readiness and visibility both resolve without a real provider.
///
/// `collapse_multiline_pastes` reproduces what Claude Code and Codex
/// actually do: a bracketed multi-line paste is replaced by a placeholder,
/// so the pasted text never appears on screen.
#[derive(Default)]
struct FakePane {
    buffers: HashMap<String, String>,
    pasted: String,
    calls: Vec<String>,
    collapse_multiline_pastes: bool,
    verifications: usize,
}

impl PromptDeliveryTmux for FakePane {
    fn verify_session(&mut self, _: &str) -> Result<(), String> {
        self.verifications += 1;
        Ok(())
    }

    fn capture_screen(&mut self, _: &str) -> Result<Vec<u8>, String> {
        Ok(format!("\u{276f} {}", self.pasted).into_bytes())
    }

    fn set_buffer(&mut self, _: &str, buffer: &str, text: &str) -> Result<(), String> {
        self.buffers.insert(buffer.to_owned(), text.to_owned());
        Ok(())
    }

    fn load_buffer(&mut self, _: &str, buffer: &str, path: &Path) -> Result<(), String> {
        let text = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
        self.buffers.insert(buffer.to_owned(), text);
        Ok(())
    }

    fn paste_buffer(&mut self, _: &str, buffer: &str) -> Result<(), String> {
        let text = self.buffers.get(buffer).cloned().unwrap_or_default();
        self.calls.push(format!("paste:{text}"));
        let lines = text.lines().count();
        let rendered = if self.collapse_multiline_pastes && lines > 1 {
            format!("[Pasted text #1 +{lines} lines]")
        } else {
            text
        };
        self.pasted.push(' ');
        self.pasted.push_str(&rendered);
        Ok(())
    }

    fn send_enter(&mut self, _: &str) -> Result<(), String> {
        self.calls.push("enter".to_owned());
        Ok(())
    }
}

fn instant() -> DeliveryTimings {
    DeliveryTimings {
        readiness_timeout: Duration::from_secs(1),
        readiness_poll: Duration::ZERO,
        visibility_timeout: Duration::from_secs(1),
        visibility_poll: Duration::ZERO,
        paste_settle: Duration::ZERO,
        completion_settle: Duration::ZERO,
    }
}

/// The shared composer places stage skills in the destination prompt, so
/// handoff submits that prompt once and does not type a second command.
#[test]
fn the_composed_prompt_is_submitted_once_without_a_follow_on_skill_command() {
    let mut delivery = PromptDelivery::with_timings(FakePane::default(), instant());
    let prompt = "Destination prompt.\n\nStage skills: [\"tdd\"]";

    submit_destination(&mut delivery, Provider::Claude, "run", prompt)
        .expect("the composed prompt lands");

    assert_eq!(
        delivery.tmux().calls,
        vec![
            format!("paste:{prompt}"),
            "enter".to_owned(),
            "enter".to_owned(),
        ]
    );
    assert_eq!(delivery.tmux().verifications, 1);
}

/// Handoff always pastes the composed destination prompt, which is
/// multi-line. A provider that collapses such a paste into a placeholder
/// never renders the prompt's text, so verification that insists on seeing
/// it fails the delivery after the prompt has in fact landed.
#[test]
fn a_multi_line_destination_prompt_lands_in_a_pane_that_collapses_pastes() {
    let pane = FakePane {
        collapse_multiline_pastes: true,
        ..Default::default()
    };
    let mut delivery = PromptDelivery::with_timings(pane, instant());
    let prompt = "Destination prompt.\n\nWork item context (factual):\nState: Review";

    submit_destination(&mut delivery, Provider::Claude, "run", prompt)
        .expect("a collapsed paste is still a delivered paste");

    assert_eq!(
        delivery.tmux().calls,
        vec![
            format!("paste:{prompt}"),
            "enter".to_owned(),
            "enter".to_owned(),
        ]
    );
}

#[tokio::test]
async fn a_refused_about_to_type_hook_prevents_delivery() {
    let live = LiveAgentSession {
        agent_run_id: "missing-run".to_owned(),
        provider: Provider::Claude,
        host: ticketry_runs::RunHostKind::Terminal,
    };
    let mut calls = 0;
    let result = deliver(&live, "prompt".to_owned(), || {
        calls += 1;
        std::future::ready(Err("marker_not_saved".to_owned()))
    })
    .await;
    assert_eq!(result, Err("marker_not_saved".to_owned()));
    assert_eq!(calls, 1);
}
