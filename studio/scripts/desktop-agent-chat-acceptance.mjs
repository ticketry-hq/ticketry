/**
 * Desktop acceptance for T3 chat tabs (Phase 1 of the T3 chat host plan).
 *
 * WebDriver cannot reach a window that holds a second web view
 * (tauri-plugin-wdio-webdriver finds its target through webview_windows()), so
 * this case builds the acceptance app with TICKETRY_AGENT_CHAT=1 and launches it
 * with TICKETRY_AGENT_CHAT_ACCEPTANCE=<report>. It shares the debug target
 * directory; the WebDriver cases rebuild their own binary before they run. The in-app driver
 * (agent_chat/acceptance_driver.rs) drives two chats, measures what AppKit
 * shows, writes the report and quits; this script asserts on the report.
 *
 * Needs a running T3 sidecar and a TICKETRY_AGENT_CHAT_DEV file naming at
 * least two runs; without them it skips and says why.
 */
import { spawn } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import process from "node:process";
import { fileURLToPath } from "node:url";

import { buildDesktopAcceptance } from "./desktop-acceptance-build.mjs";
import { defaultDesktopBinary } from "./desktop-webdriver-session.mjs";

const RUN_LIMIT_MS = 240_000;

const EXPECTED_CHORDS = {
  "⌘→": "workspace-tab-next",
  "⌘←": "workspace-tab-previous",
  "⌘W": "close-tab",
  "⌘=": "zoom-in",
  a: null,
};

/** Every way the report falls short; empty means the case passed. */
export function agentChatReportFailures(report) {
  if (report.failed) return [`the run failed: ${report.failed}`];
  const failures = [];
  for (const [run, first] of Object.entries(report.firstLive ?? {})) {
    if (!first.live) failures.push(`chat ${run} never became live`);
  }
  const switching = report.switching ?? {};
  if (switching.failed) failures.push(`switching: ${switching.failed}`);
  for (const violation of switching.violations ?? []) {
    failures.push(`switching showed the wrong page: ${JSON.stringify(violation)}`);
  }
  for (const cycle of switching.cycles ?? []) {
    if (cycle.shownAfterMs == null) failures.push(`switching: chat ${cycle.run} was not shown within 400 ms`);
  }
  const overlay = report.overlay ?? {};
  if (overlay.failed) failures.push(`overlay: ${overlay.failed}`);
  else {
    if (!overlay.commandsOk) failures.push("overlay: set_overlay failed");
    if (overlay.hiddenAtOnce !== true) failures.push("overlay: the chat stayed visible under the overlay");
    if (!overlay.keyboardLeftChat) failures.push("overlay: the chat kept the keyboard under the overlay");
    if (!overlay.shownAgain) failures.push("overlay: the chat did not come back when the overlay closed");
    if (overlay.heldKeyboardBefore && !overlay.keyboardRestored) failures.push("overlay: the keyboard did not return to the chat");
  }
  const chords = report.chords ?? {};
  for (const press of chords.presses ?? []) {
    if (press.skipped) { failures.push(`chord ${press.key} skipped: ${press.skipped}`); continue; }
    if (!press.posted) { failures.push(`chord ${press.key} was not posted`); continue; }
    const expected = EXPECTED_CHORDS[press.key];
    const names = press.chords.map((chord) => chord.chord);
    if (expected === null && names.length) failures.push(`${press.key} should reach the page but reported ${names.join(", ")}`);
    if (expected && (names.length !== 1 || names[0] !== expected || press.chords[0].handle !== chords.chatLabel)) {
      failures.push(`${press.key} should report ${expected} from ${chords.chatLabel}; got ${JSON.stringify(press.chords)}`);
    }
    if (expected === "zoom-in" && !press.chatKeptKeyboard) failures.push(`${press.key} should leave the keyboard in the chat`);
  }
  if (switching.unanswered) failures.push(`switching: a shown chat did not answer the route sample ${switching.unanswered} times`);
  for (const drift of report.drift ?? []) {
    if (drift.failed) { failures.push(`drift (${drift.push}): ${drift.failed}`); continue; }
    if (drift.violations?.length) failures.push(`drift (${drift.push}) showed a page off the thread`);
    if (drift.unanswered) failures.push(`drift (${drift.push}): a shown chat did not answer the route sample ${drift.unanswered} times`);
    if (!drift.returnedLive) failures.push(`drift (${drift.push}) did not return to the thread (state ${drift.state})`);
  }
  const opened = report.newWindow ?? {};
  if (opened.webviewsAfter !== opened.webviewsBefore || opened.windowsAfter !== opened.windowsBefore) {
    failures.push(`window.open created a web view or window: ${JSON.stringify(opened)}`);
  }
  const unused = report.unusedView ?? {};
  if (unused.failed) failures.push(`unused chat: ${unused.failed}`);
  else {
    if (!unused.keptBeforeLimit) failures.push("unused chat: closed before its time");
    if (!unused.closed) failures.push("unused chat: still open past the limit");
    if (!unused.pageEnded) failures.push("unused chat: its page went on running after the close");
    if (!unused.selectedStayed) failures.push("unused chat: the selected chat was closed too");
    if (!unused.newView || !unused.sameThread || !unused.returnedLive) failures.push("unused chat: its thread did not come back when selected");
    if (!unused.savedDataKept) failures.push("unused chat: what its page had saved was lost");
    if (unused.readingPosition !== "kept" && unused.readingPosition !== "too short to scroll") failures.push(`unused chat: it did not come back where it was left (${unused.readingPosition})`);
  }
  return failures;
}

function runOnce(binary, environment) {
  return new Promise((resolve, reject) => {
    const child = spawn(binary, [], { env: environment, stdio: ["ignore", "inherit", "inherit"] });
    const timer = setTimeout(() => {
      child.kill("SIGKILL");
      reject(new Error(`the acceptance app did not finish within ${RUN_LIMIT_MS / 1000} s`));
    }, RUN_LIMIT_MS);
    child.once("error", (error) => { clearTimeout(timer); reject(error); });
    child.once("exit", (code) => { clearTimeout(timer); resolve(code); });
  });
}

async function main() {
  const endpointFile = process.env.TICKETRY_AGENT_CHAT_DEV;
  if (!endpointFile || !existsSync(endpointFile)) {
    console.log("SKIPPED agent-chat desktop acceptance: set TICKETRY_AGENT_CHAT_DEV to a development file naming two runs on a running T3 sidecar.");
    return;
  }
  const environment = { ...process.env, TICKETRY_AGENT_CHAT: "1" };
  if (process.env.TICKETRY_DESKTOP_ACCEPTANCE_SKIP_BUILD !== "1") await buildDesktopAcceptance({ environment });
  const root = mkdtempSync(path.join(os.tmpdir(), "ticketry-agent-chat-"));
  const reportPath = path.join(root, "report.json");
  try {
    const code = await runOnce(defaultDesktopBinary({ environment }), {
      ...environment,
      MUXED_DATA_DIR: path.join(root, "data"),
      MUXED_FORCE_SQLITE: "true",
      TICKETRY_AGENT_CHAT_ACCEPTANCE: reportPath,
    });
    if (!existsSync(reportPath)) throw new Error(`the acceptance app exited ${code} without a report`);
    const report = JSON.parse(readFileSync(reportPath, "utf8"));
    if (report.skipped) {
      console.log(`SKIPPED agent-chat desktop acceptance: ${report.skipped}`);
      return;
    }
    const failures = agentChatReportFailures(report);
    console.log(JSON.stringify(report, null, 2));
    if (failures.length) throw new Error(`agent-chat desktop acceptance failed:\n- ${failures.join("\n- ")}`);
    console.log("Ticketry agent-chat desktop acceptance passed.");
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  main().catch((error) => {
    console.error(error.message);
    process.exitCode = 1;
  });
}
