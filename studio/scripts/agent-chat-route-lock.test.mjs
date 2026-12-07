// Runs the T3 chat route lock (src-tauri/native/agent-chat/t3-chat-route-lock.js) against a
// stubbed page: the lock's document-start decisions, without a browser.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import vm from "node:vm";

const lockPath = path.join(path.dirname(fileURLToPath(import.meta.url)), "..", "src-tauri", "native", "agent-chat", "t3-chat-route-lock.js");
const ENV = "env-1";
const THREAD = `/${ENV}/thread-a`;
const source = readFileSync(lockPath, "utf8").replaceAll("__ENV__", JSON.stringify(ENV));

function sessionStore() {
  const map = new Map();
  return {
    getItem: (key) => (map.has(key) ? map.get(key) : null),
    setItem: (key, value) => map.set(key, String(value)),
  };
}

/** Starts a document at `pathname` with the given view storage; returns what the lock did. */
function startDocument(pathname, storage, now = 1_000_000) {
  const replaced = [];
  const style = new Map();
  const window = {
    sessionStorage: storage,
    history: { state: null, pushState() {}, replaceState() {} },
    addEventListener() {},
    dispatchEvent() {},
  };
  const context = {
    window,
    location: { pathname, replace: (url) => replaced.push(url) },
    document: {
      documentElement: { style: { setProperty: (k, v) => style.set(k, v), removeProperty: (k) => style.delete(k) } },
      addEventListener() {},
    },
    Date: { now: () => now },
    JSON,
    RegExp,
    PopStateEvent: class {},
    setTimeout,
  };
  vm.runInNewContext(source, context);
  return { state: window.__ticketryRoute, replaced, hidden: style.get("visibility") === "hidden" };
}

test("a thread page records its thread and stays visible", () => {
  const storage = sessionStore();
  const page = startDocument(THREAD, storage);
  assert.equal(page.state.locked, THREAD);
  assert.equal(page.hidden, false);
  assert.equal(storage.getItem("ticketry.chat.threadPath"), THREAD);
});

test("a full load off the thread goes back at document start, hidden", () => {
  const storage = sessionStore();
  startDocument(THREAD, storage);
  const page = startDocument("/", storage);
  assert.deepEqual(page.replaced, [THREAD]);
  assert.equal(page.hidden, true);
  assert.equal(page.state.locked, null);
  assert.equal(page.state.gaveUp, null);
});

test("a page that keeps loading off the thread gives up as bounced", () => {
  const storage = sessionStore();
  startDocument(THREAD, storage);
  assert.equal(startDocument("/", storage, 1_000).replaced.length, 1);
  assert.equal(startDocument("/", storage, 2_000).replaced.length, 1);
  const third = startDocument("/", storage, 3_000);
  assert.deepEqual(third.replaced, []);
  assert.equal(third.state.gaveUp, "bounced");
  // Outside the 10 s window the page may go back again.
  assert.equal(startDocument("/", storage, 20_000).replaced.length, 1);
});

test("the sign-in page is never redirected", () => {
  const storage = sessionStore();
  startDocument(THREAD, storage);
  const page = startDocument("/pair", storage);
  assert.deepEqual(page.replaced, []);
  assert.equal(page.state.gaveUp, "pair");
  assert.equal(page.hidden, true);
});

test("a view that never held its thread stays hidden for the guard", () => {
  const page = startDocument("/", sessionStore());
  assert.deepEqual(page.replaced, []);
  assert.equal(page.hidden, true);
  assert.equal(page.state.gaveUp, null);
});
