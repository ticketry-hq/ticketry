import { readFile } from "node:fs/promises";
import type { Page } from "@playwright/test";

// The desktop chat view's document-start script, as the desktop app embeds it.
const INIT_SCRIPT = new URL("../src-tauri/native/agent-chat/t3-chat-init.t3-0.1.14.js", import.meta.url);

// Never served by a real host: the page is answered by `page.route`.
export const T3_FIXTURE_ORIGIN = "http://t3-fixture.invalid";

// T3 0.1.14's chat header and thread details card, reduced to the elements and
// attributes Ticketry's chrome rules select. Captured from a running t3@0.1.14
// thread page (CDN-3616 probe). Wide: T3 places the card inline and the toggle
// is a plain toggle. Narrow: the card is a popover and the toggle is its
// trigger (`aria-haspopup="dialog"`). Every Command+letter chord that reaches the page
// is recorded on `window.__chordsSeen`, as T3's own shortcut listener would see it.
function t3ThreadPage(mode: "wide" | "narrow"): string {
  const toggleAttrs = mode === "wide" ? 'aria-pressed="true"' : 'aria-haspopup="dialog"';
  const block = (id: string, text: string) =>
    `<div data-thread-details-block-id="${id}"><button aria-label="Move ${text}">::</button><div data-thread-details-block>${text}</div></div>`;
  const card = `
    <div class="dropdown-glass" style="border:1px solid rgba(214,222,235,.1);border-radius:16px;backdrop-filter:blur(16px);background:rgba(17,19,23,.83)" data-thread-details-card>
      <section aria-label="Workspace">
        ${block("environment", "Machine")}${block("openIn", "Open in Zed")}${block("scripts", "Add project script")}
      </section>
      <section aria-label="Version Control">
        ${block("branch", "main")}${block("git", "Publish repository Changes")}${block("repositories", "")}
      </section>
      <section aria-label="Lineage">${block("relationships", "Side chats")}</section>
    </div>`;
  const details = mode === "wide"
    ? `<aside data-thread-details-panel="inline" style="position:absolute;right:12px;top:12px;width:280px">${card}</aside>`
    : `<div role="dialog"><div data-thread-details-panel="popover">${card}</div></div>`;
  return `<!doctype html><html><head><title>T3 fixture</title></head><body style="margin:0">
  <div data-chat-column style="--chat-header-height:52px;position:relative;height:100vh">
    <header data-chat-header style="height:52px;padding:0 12px;border-bottom:1px solid #333">
      <div data-workspace-titlebar-controls style="position:fixed;top:0;right:12px;height:52px;display:flex;align-items:center">
        <span><button aria-label="Maximize panel">M</button></span>
        <div><div data-panel-layout-controls style="display:flex;gap:4px">
          <span data-thread-panel-toggle><button data-slot="toggle" ${toggleAttrs} aria-label="Toggle thread details panel" style="width:28px;height:28px">D</button></span>
          <span><button aria-label="Toggle terminal drawer" style="width:28px;height:28px">T</button></span>
          <span><button aria-label="Toggle right panel" data-right-panel-toggle style="width:28px;height:28px">R</button></span>
        </div></div>
      </div>
      <nav aria-label="Thread breadcrumb"><button aria-label="New thread in repo">repo</button></nav>
    </header>
    ${details}
    <textarea aria-label="Composer"></textarea>
  </div>
  <script>
    window.__chordsSeen = [];
    window.addEventListener("keydown", (e) => {
      if (e.metaKey && e.code.startsWith("Key")) window.__chordsSeen.push((e.shiftKey ? "Shift+" : "") + (e.altKey ? "Alt+" : "") + e.code);
    }, { capture: true });
  </script>
  </body></html>`;
}

/** Opens the T3-shaped thread page with Ticketry's init script, as a desktop chat view loads it. */
export async function openT3ThreadFixture(page: Page, mode: "wide" | "narrow"): Promise<void> {
  await page.addInitScript({ content: await readFile(INIT_SCRIPT, "utf8") });
  await page.route(`${T3_FIXTURE_ORIGIN}/**`, (route) =>
    route.fulfill({ contentType: "text/html", body: t3ThreadPage(mode) }));
  await page.goto(`${T3_FIXTURE_ORIGIN}/env/thread`);
}

/** The Command chords T3's own listener received, e.g. `Shift+KeyB`. */
export function chordsSeenByT3(page: Page): Promise<string[]> {
  return page.evaluate(() => (window as unknown as { __chordsSeen: string[] }).__chordsSeen);
}
