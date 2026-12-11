import type { Page } from "@playwright/test";

type StatusFact = {
  event_kind: string;
  subject_kind: string;
  subject_id: string;
  work_item_id: string | null;
  payload: Record<string, unknown>;
};

/** Controls the server end of the existing browser status subscription. */
export async function installControlledStatusFeed(page: Page) {
  await page.addInitScript(() => {
    const originalFetch = window.fetch.bind(window);
    window.fetch = async (input, init) => {
      const url = typeof input === "string" ? input : input instanceof URL ? input.href : input.url;
      if (!url.endsWith("/graphql/subscribe") || typeof init?.body !== "string") return originalFetch(input, init);
      const body = JSON.parse(init.body) as { request: string };
      const request = JSON.parse(body.request) as { operationName: string; variables: { projectId: string; afterCursor?: number } };
      if (request.operationName !== "RunStatusStream") return originalFetch(input, init);
      let cursor = request.variables.afterCursor ?? 0;
      const projectId = request.variables.projectId;
      const encoder = new TextEncoder();
      const stream = new ReadableStream<Uint8Array>({
        start(controller) {
          const emit = (frame: unknown) => controller.enqueue(encoder.encode(
            `data: ${JSON.stringify({ type: "next", payload: { data: { run_status_stream: frame } } })}\n\n`,
          ));
          emit({ __typename: "RunStatusCaughtUp", project_id: projectId, cursor });
          const changed = (event: Event) => {
            emit({
              ...(event as CustomEvent<StatusFact>).detail,
              __typename: "RunStatusEvent", project_id: projectId, cursor: ++cursor,
              event_id: `browser-status-${cursor}`, payload_version: 1,
              agent_run_id: null, automation_attempt_id: null, committed_at: new Date().toISOString(),
            });
          };
          window.addEventListener("ticketry-browser-status", changed);
          document.documentElement.setAttribute("data-test-status-subscribed", "true");
          init.signal?.addEventListener("abort", () => {
            window.removeEventListener("ticketry-browser-status", changed);
            document.documentElement.removeAttribute("data-test-status-subscribed");
            controller.close();
          }, { once: true });
        },
      });
      return new Response(stream, { headers: { "Content-Type": "text/event-stream" } });
    };
  });
}

export async function emitControlledStatus(page: Page, fact: StatusFact) {
  await page.locator("html[data-test-status-subscribed]").waitFor({ state: "attached" });
  await page.evaluate(detail => window.dispatchEvent(new CustomEvent("ticketry-browser-status", { detail })), fact);
}
