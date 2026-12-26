import assert from "node:assert/strict";
import test from "node:test";

import { agentChatReportFailures } from "./desktop-agent-chat-acceptance.mjs";

const label = "agent-chat-1";
const chord = (name) => [{ handle: label, runId: "run-a", chord: name }];

function passingReport() {
  return {
    runs: ["run-a", "run-b"],
    firstLive: { "run-a": { live: true, ms: 900 }, "run-b": { live: true, ms: 700 } },
    switching: { samples: 120, cycles: [{ run: "run-b", shownAfterMs: 30 }], violations: [], unanswered: 0, lockHidden: 0 },
    overlay: { heldKeyboardBefore: true, commandsOk: true, hiddenAtOnce: true, keyboardLeftChat: true, shownAgain: true, keyboardRestored: true },
    chords: {
      chatLabel: label,
      presses: [
        { key: "⌘→", posted: true, chords: chord("workspace-tab-next") },
        { key: "⌘←", posted: true, chords: chord("workspace-tab-previous") },
        { key: "⌘W", posted: true, chords: chord("close-tab") },
        { key: "⌘=", posted: true, chords: chord("zoom-in"), chatKeptKeyboard: true },
        { key: "a", posted: true, chords: [] },
      ],
    },
    drift: [{ push: "in-app route", pushed: true, violations: [], unanswered: 0, lockHidden: 3, returnedLive: true, state: "live" }],
    newWindow: { asked: true, webviewsBefore: 3, webviewsAfter: 3, windowsBefore: 0, windowsAfter: 0 },
    unusedView: { keptBeforeLimit: true, closed: true, pageEnded: true, selectedStayed: true, newView: true, sameThread: true, returnedLive: true, liveAfterMs: 800, readingPosition: "kept", savedDataKept: true },
  };
}

test("a clean report passes", () => {
  assert.deepEqual(agentChatReportFailures(passingReport()), []);
});

test("a wrong page seen mid-switch fails the case", () => {
  const report = passingReport();
  report.switching.violations.push({ ms: 32, shownRun: "run-a", selectedRun: "run-b", onThread: true });
  assert.match(agentChatReportFailures(report).join("\n"), /switching showed the wrong page/);
});

test("a chat left visible under an overlay fails the case", () => {
  const report = passingReport();
  report.overlay.hiddenAtOnce = false;
  assert.match(agentChatReportFailures(report).join("\n"), /stayed visible under the overlay/);
});

test("a swallowed page key and a missing tab chord both fail", () => {
  const report = passingReport();
  report.chords.presses[0].chords = [];
  report.chords.presses[3].chatKeptKeyboard = false;
  report.chords.presses[4].chords = chord("close-tab");
  const failures = agentChatReportFailures(report).join("\n");
  assert.match(failures, /⌘→ should report workspace-tab-next/);
  assert.match(failures, /⌘= should leave the keyboard in the chat/);
  assert.match(failures, /a should reach the page/);
});

test("a drifted page on screen or a new window fails the case", () => {
  const report = passingReport();
  report.drift[0].violations = [{ ms: 48, onThread: false, lockHidden: false }];
  report.newWindow.webviewsAfter = 4;
  const failures = agentChatReportFailures(report).join("\n");
  assert.match(failures, /showed a page off the thread/);
  assert.match(failures, /window.open created/);
});

test("an unused chat that stays open, takes the selected one along or loses its data fails", () => {
  const report = passingReport();
  report.unusedView = { ...report.unusedView, closed: false, pageEnded: false, selectedStayed: false, readingPosition: "lost", savedDataKept: false };
  const failures = agentChatReportFailures(report).join("\n");
  assert.match(failures, /still open past the limit/);
  assert.match(failures, /went on running after the close/);
  assert.match(failures, /the selected chat was closed too/);
  assert.match(failures, /had saved was lost/);
});

test("a shown chat that cannot be sampled fails rather than passing unseen", () => {
  const report = passingReport();
  report.switching.unanswered = 2;
  assert.match(agentChatReportFailures(report).join("\n"), /did not answer the route sample 2 times/);
});
