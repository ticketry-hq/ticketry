import type { Page } from "@playwright/test";

/**
 * Supplies the native remote-view states. By default the owning Mac reports
 * an incompatible version; `unreachable` makes each select report the owning
 * Mac unreachable, as native does for `BoardChatResolution::Unreachable`,
 * until `reachable()` lets the next select go live.
 *
 * A version mismatch recovers the way the desktop host does
 * (`agent_chat::remote_version_recovery`): while the refused selection is
 * still selected, the host re-checks the fake peer on its own and reports
 * the verified external thread, then Loading and Live for that same
 * selection once the peer is compatible. `externalAvailable()` and
 * `compatible()` only change the fake peer; the page sends no new select,
 * and a deselect ends the recovery. This host is a browser mock: the cases
 * prove the page's half of the contract. The native trigger itself is proven
 * in Rust (`agent_chat/remote_chat_app_tests.rs`).
 */
export async function mockRemoteChatView(page: Page, { unreachable = false } = {}) {
  const opened: string[] = [];
  await page.exposeFunction("openRemoteFixtureThread", (runId: string) => { opened.push(runId); });
  await page.route(/\/src\/runtime\/browserRuntime\.ts(?:\?.*)?$/, async (route) => {
    const response = await route.fetch();
    const source = await response.text();
    const declaration = "export function createBrowserRuntime(";
    if (!source.includes(declaration)) throw new Error("Browser runtime export unavailable.");
    await route.fulfill({ response, body: source.replace(declaration, "function originalBrowserRuntime(") + `
export function createBrowserRuntime(options) {
  const runtime = originalBrowserRuntime(options);
  const stateListeners = new Set();
  let selected = null;
  let selects = 0;
  const peerScenario = ${unreachable};
  let peerUnreachable = peerScenario;
  let peerCompatible = false;
  let peerVerified = false;
  let waiting = null;
  let shown = null;
  function emit(state) {
    if (selected) for (const listener of stateListeners) listener({ ...selected, state });
  }
  function recheck() {
    if (!waiting || waiting !== selected) return;
    if (peerCompatible) {
      waiting = null;
      emit("loading");
      emit("live");
    } else if (peerVerified && shown !== "remote-version-mismatch") {
      shown = "remote-version-mismatch";
      emit(shown);
    }
  }
  window.setInterval(recheck, 100);
  window.setRemoteFixtureCompatible = () => { peerCompatible = true; };
  window.setRemoteFixtureExternalAvailable = () => { peerVerified = true; };
  window.setRemoteFixtureReachable = () => { peerUnreachable = false; };
  window.remoteFixtureSelects = () => selects;
  return {
    ...runtime,
    agentChat: {
      ...runtime.agentChat,
      remoteViews: {
        select: async (runId, selection) => {
          selects += 1;
          selected = { runId, selection };
          waiting = null;
          if (peerUnreachable) emit("host-unreachable");
          else if (peerScenario || peerCompatible) emit("live");
          else {
            shown = peerVerified ? "remote-version-mismatch" : "remote-version-mismatch-no-external";
            waiting = selected;
            emit(shown);
          }
        },
        deselect: async () => { selected = null; waiting = null; },
        place: async () => {},
        setOverlay: async () => {},
        focus: async () => {},
        close: async () => {},
        subscribeState: async (listener) => {
          stateListeners.add(listener);
          return () => stateListeners.delete(listener);
        },
        openInT3: async (runId) => window.openRemoteFixtureThread(runId),
      },
    },
  };
}
` });
  });
  return {
    opened,
    externalAvailable: () => page.evaluate(() =>
      (window as Window & { setRemoteFixtureExternalAvailable(): void }).setRemoteFixtureExternalAvailable()),
    compatible: () => page.evaluate(() => (window as Window & { setRemoteFixtureCompatible(): void }).setRemoteFixtureCompatible()),
    reachable: () => page.evaluate(() => (window as Window & { setRemoteFixtureReachable(): void }).setRemoteFixtureReachable()),
    selects: () => page.evaluate(() => (window as Window & { remoteFixtureSelects(): number }).remoteFixtureSelects()),
  };
}
