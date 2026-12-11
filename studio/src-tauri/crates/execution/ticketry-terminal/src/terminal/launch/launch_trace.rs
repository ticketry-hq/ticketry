//! What the launch trace learns from a request before any stage runs.

use ticketry_diagnostics as trace;
use ticketry_launch::CreateTerminalSession;

pub(super) fn interactive_launch_surface(
    request: &CreateTerminalSession,
) -> Option<trace::LaunchRequestSurface> {
    if request.kind.is_shell() || request.resume_from_agent_run_id.is_some() {
        return None;
    }
    if request.provider.is_some() {
        return Some(trace::LaunchRequestSurface::StudioLaunchPicker);
    }
    (request.kind == ticketry_launch::TerminalLaunchKind::Task)
        .then_some(trace::LaunchRequestSurface::DefaultCodingAgent)
}

/// Records what the trace can know from the request itself, before any stage
/// has run. Interactive requests carry no provider yet; authority supplies it.
pub(super) fn note_requested_launch(request: &CreateTerminalSession) {
    if let Some(attempt) = trace::current() {
        attempt.note(|facts| {
            facts.project_id = Some(request.project_id.clone());
            facts.work_item_id = Some(request.issue_id.clone());
            facts.provider = request.provider.clone();
            facts.model = request.model.clone();
            facts.reasoning = request.reasoning.clone();
            facts.scope = Some(request.kind.scope().to_owned());
        });
    }
}
