// An operator records each observation from Ticketry's normal UI.
const both = ["A-to-B", "B-to-A"];
const local = ["local"];

export const cases = [
  { id: "board-sync", phase: "smoke", directions: both, checks: [
    "joined-with-backup", "same-ticket-key", "edits-arrive-both-ways", "resumes-after-reopen",
  ] },
  { id: "live-chat", phase: "smoke", directions: both, checks: [
    "right-device-and-thread", "remote-message-and-reply-visible-here", "same-turn-confirmed-on-owner",
  ] },
  { id: "move", phase: "smoke", directions: both, checks: [
    "destination-at-pushed-head", "fresh-chat-has-original-link-and-scoped-tools",
    "workflow-or-added-mark-preserved", "source-moved-and-readable",
  ] },
  { id: "remote-launch", phase: "smoke", directions: both, checks: [
    "local-is-default", "one-destination-run-with-initiating-person",
    "destination-uses-its-checkout-and-tools", "other-chat-stays-live",
  ] },
  { id: "window-close", phase: "smoke", directions: local, checks: [
    "red-close-hides-window", "same-process-syncs-with-window-closed",
    "dock-reopens", "quit-stops-and-peer-sees-unreachable",
  ] },
  { id: "leave-remove-conflict", phase: "operator", directions: local, checks: [
    "leave-keeps-local-board", "removed-peer-stops-replicating",
    "move-conflict-preserves-both-checkouts-and-source-chat",
  ] },
  { id: "retry-and-clone", phase: "final", directions: both, checks: [
    "lost-move-reply-reuses-destination", "missing-folder-clone-continues-move",
    "lost-launch-reply-reuses-run", "withdrawn-consent-refuses-stale-launch",
  ] },
  { id: "remote-workflow", phase: "final", directions: both, checks: [
    "unreachable-owner-refuses-dependent-transition", "reachable-owner-acts-on-workflow-only",
    "closed-ticket-ends-remote-runs-on-catch-up",
  ] },
  { id: "version-recovery", phase: "final", directions: both, checks: [
    "board-version-pause-names-peer-and-keeps-local-edits",
    "board-sync-resumes-after-versions-match",
    "incompatible-chat-offers-t3-and-recovers-in-place",
  ] },
  { id: "signed-login-update", phase: "operator-final", directions: local, checks: [
    "signed-install-starts-hidden-at-login", "login-disabled-prevents-start",
    "signed-update-restarts-hidden-and-sync-resumes",
  ] },
];
