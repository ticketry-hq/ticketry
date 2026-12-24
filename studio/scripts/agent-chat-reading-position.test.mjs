// Runs the T3 chat reading position script
// (src-tauri/native/agent-chat/t3-chat-reading-position.t3-0.1.14.js) against a stubbed
// timeline: which positions it saves, and where a page loaded again ends up.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import vm from "node:vm";

const scriptPath = path.join(path.dirname(fileURLToPath(import.meta.url)), "..", "src-tauri", "native", "agent-chat", "t3-chat-reading-position.t3-0.1.14.js");
const source = readFileSync(scriptPath, "utf8");
const THREAD = "/env-1/thread-a";
const KEY = `ticketry.chat.readingPosition:${THREAD}`;
const VIEW = 500;
const ROW = 200;

/** localStorage's surface over an object, keys enumerable as in a browser. */
function store(entries = {}) {
  const storage = { ...entries };
  Object.defineProperties(storage, {
    getItem: { value: (key) => storage[key] ?? null },
    setItem: { value: (key, value) => { storage[key] = String(value); } },
    removeItem: { value: (key) => { delete storage[key]; } },
  });
  return storage;
}

/** A page showing `rows`; like T3's list, only rows near the view exist. */
function openPage(storage, { rows, launch = "launch-1", locked = THREAD, earlier = [] }) {
  const listeners = {};
  const timers = [];
  let now = 0;
  const listen = (type, handler) => { (listeners[type] ??= []).push(handler); };
  const unlisten = (type, handler) => { listeners[type] = (listeners[type] ?? []).filter((each) => each !== handler); };
  const fire = (type, event) => { for (const handler of [...(listeners[type] ?? [])]) handler(event); };
  const shown = [...rows];
  const style = new Map();
  let top = Math.max(0, rows.length * ROW - VIEW);
  const list = {
    clientHeight: VIEW,
    get scrollHeight() { return shown.length * ROW; },
    get scrollTop() { return top; },
    set scrollTop(value) {
      top = Math.max(0, Math.min(value, shown.length * ROW - VIEW));
      fire("scroll", { target: list });
    },
    style: { setProperty: (key, value) => style.set(key, value), removeProperty: (key) => style.delete(key) },
    matches: () => true,
    dispatchEvent: (event) => fire(event.type, { ...event, isTrusted: false }),
    getBoundingClientRect: () => ({ top: 80 }),
    querySelector: () => list.querySelectorAll("[data-timeline-row-id]")[0] ?? null,
    querySelectorAll: (selector) => selector.startsWith("button")
      ? (earlier.length ? [button] : [])
      : shown
          .map((id, index) => ({
            dataset: { timelineRowId: id },
            offsetHeight: ROW,
            getBoundingClientRect: () => ({ top: 80 + index * ROW - top }),
          }))
          .filter((row) => { const at = row.getBoundingClientRect().top - 80; return at > -ROW && at < VIEW; }),
  };
  const button = {
    closest: (selector) => (selector === "[data-timeline-row-id]" ? null : selector.startsWith("button") ? button : list),
    click: () => {
      fire("click", { target: button });
      const loaded = earlier.splice(0);
      shown.unshift(...loaded);
      top += loaded.length * ROW;
    },
  };
  const window = { __ticketryRoute: { locked }, localStorage: storage, addEventListener: listen, removeEventListener: unlisten };
  vm.runInNewContext(source.replace("__LAUNCH__;", `${JSON.stringify(launch)};`), {
    window,
    document: { addEventListener: listen, querySelector: () => list },
    WheelEvent: class { constructor(type, init) { Object.assign(this, init, { type }); } },
    Date: { now: () => now },
    setTimeout: (run, delay) => { timers.push({ run, at: now + delay }); return timers.length; },
    clearTimeout: (id) => { if (timers[id - 1]) timers[id - 1].run = () => {}; },
  });
  return {
    list,
    button,
    shown,
    wheel: () => fire("wheel", { isTrusted: true }),
    concealed: () => style.get("visibility") === "hidden",
    /** Lets `ms` pass on the page's clock. */
    pass(ms) {
      const until = now + ms;
      for (;;) {
        const next = timers.filter((timer) => !timer.done && timer.at <= until).sort((a, b) => a.at - b.at)[0];
        if (!next) break;
        next.done = true;
        now = next.at;
        next.run();
      }
      now = until;
    },
    /** The topmost visible row and its distance from the top of the view. */
    place: () => `${shown[Math.floor(top / ROW)]} ${-(top % ROW)}`,
  };
}

const rows = (from, to) => Array.from({ length: to - from + 1 }, (_, index) => `row-${from + index}`);

function leaveAt(storage, top, page = { rows: rows(1, 40) }) {
  const left = openPage(storage, page);
  left.list.scrollTop = top;
  left.pass(1_000);
  return left.place();
}

test("a chat closed while scrolled up comes back to the same place", () => {
  const storage = store();
  const place = leaveAt(storage, 2_130);
  assert.equal(place, "row-11 -130");
  const page = openPage(storage, { rows: rows(1, 40) });
  page.pass(1_000);
  assert.equal(page.place(), place);
  assert.equal(page.concealed(), false);
});

test("messages that arrived while the chat was closed do not move the place", () => {
  const storage = store();
  const place = leaveAt(storage, 2_130);
  const page = openPage(storage, { rows: rows(1, 70) });
  page.pass(3_000);
  assert.equal(page.place(), place);
});

test("the next row marks the place when the first one was replaced", () => {
  const storage = store();
  leaveAt(storage, 2_130);
  const page = openPage(storage, { rows: rows(1, 40).map((id) => (id === "row-11" ? "turn-fold:11" : id)) });
  page.pass(3_000);
  assert.equal(page.place(), "turn-fold:11 -130");
});

test("a place in earlier turns loads them again", () => {
  const storage = store();
  const left = openPage(storage, { rows: rows(31, 60), earlier: rows(1, 30) });
  left.list.scrollTop = 0;
  left.button.click();
  left.list.scrollTop = 1_050;
  left.pass(1_000);
  assert.equal(left.place(), "row-6 -50");
  const page = openPage(storage, { rows: rows(31, 60), earlier: rows(1, 30) });
  page.pass(5_000);
  assert.equal(page.place(), "row-6 -50");
});

test("a chat left at its end opens at the end and saves nothing", () => {
  const storage = store();
  const left = openPage(storage, { rows: rows(1, 40) });
  left.list.scrollTop = 2_130;
  left.pass(1_000);
  assert.deepEqual(Object.keys(storage), [KEY]);
  left.list.scrollTop = left.list.scrollHeight;
  left.pass(1_000);
  assert.deepEqual(Object.keys(storage), []);
  const page = openPage(storage, { rows: rows(1, 40) });
  page.pass(3_000);
  assert.equal(page.place(), "row-38 -100");
});

test("a new launch opens every chat at its end and drops the old positions", () => {
  const storage = store({ "t3code:draft": "kept", "ticketry.chat.readingPosition:/env-1/thread-b": "not json" });
  leaveAt(storage, 2_130);
  const page = openPage(storage, { rows: rows(1, 40), launch: "launch-2" });
  page.pass(3_000);
  assert.equal(page.place(), "row-38 -100");
  assert.deepEqual(Object.keys(storage), ["t3code:draft"]);
});

test("the person's own scroll stops the return at once", () => {
  const storage = store();
  leaveAt(storage, 2_130);
  const page = openPage(storage, { rows: rows(1, 40) });
  page.wheel();
  assert.equal(page.concealed(), false);
  page.list.scrollTop = 6_000;
  page.pass(3_000);
  assert.equal(page.place(), "row-31 0");
});

test("a place that no longer exists leaves the chat at its end, visible", () => {
  const storage = store();
  leaveAt(storage, 2_130);
  const page = openPage(storage, { rows: rows(101, 140) });
  page.pass(1_200);
  assert.equal(page.concealed(), false);
  page.pass(8_000);
  assert.equal(page.place(), "row-138 -100");
  assert.ok(storage[KEY], "the position stays until the person scrolls");
});

test("a page that is not on a thread is left alone", () => {
  const storage = store({ [KEY]: "x" });
  openPage(storage, { rows: rows(1, 40), locked: null }).pass(1_000);
  assert.deepEqual(Object.keys(storage), [KEY]);
});
