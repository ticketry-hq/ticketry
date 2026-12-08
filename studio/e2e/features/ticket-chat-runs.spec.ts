import { writeFile } from "node:fs/promises";
import { join } from "node:path";
import { expect, test, type Page, type Route } from "@playwright/test";
import { featureSuite } from "./featureSuite";
import { seedProject, cleanupWorkItemsFixture } from "../work-items-migration-support";
import { configureCodexDefault } from "../support";
import { prepareLaunch, observeLaunch, assertTaskLaunch } from "../agent-launch-support";

// The e2e stack runs no chat host, so Rust always resolves a ticket run to
// the terminal there. The refusal cases answer the first launch request
// themselves with the refusal a chat host would give, and let the way out
// reach the real stack.

async function refuseOnce(
  page: Page,
  operation: string,
  answers: ((route: Route) => Promise<void>)[],
): Promise<Record<string, unknown>[]> {
  const sent: Record<string, unknown>[] = [];
  await page.route("**/graphql", async (route) => {
    const body = route.request().postDataJSON();
    if (body?.operationName !== operation) {
      await route.fallback();
      return;
    }
    sent.push(body.variables);
    const answer = answers.shift();
    if (answer) await answer(route);
    else await route.fallback();
  });
  return sent;
}

function launchRefused(code: string) {
  return (route: Route) => route.fulfill({
    contentType: "application/json",
    body: JSON.stringify({ errors: [{ message: code, extensions: { code } }] }),
  });
}

function runNowRefused(code: string, detail: string) {
  return (route: Route) => route.fulfill({
    contentType: "application/json",
    body: JSON.stringify({
      data: {
        run_now: {
          __typename: "RunNowPayload",
          target_id: route.request().postDataJSON().variables.idOrKey,
          code,
          detail,
          remedy: null,
          committed_state: null,
          committed_issue_type: null,
          run: null,
        },
      },
    }),
  });
}

featureSuite("ticket-chat-runs", { isolation: "case" }, () => {
  test.beforeEach(() => { test.setTimeout(60_000); });
  test.beforeAll(async ({ request }) => {
    await seedProject(request); await configureCodexDefault(request);
    await writeFile(join(process.env.TICKETRY_E2E_PROVIDER_DIR!, "agent-control.json"), JSON.stringify({ mode: "success" }));
  });
  test.afterAll(async () => { await cleanupWorkItemsFixture(); });

  test("names the terminal beside Run item and sends no host for the default", { tag: "@case-ticket-chat-run-item-host" }, async ({ page, request }) => {
    const item = await prepareLaunch(page, request, "chat host chip");
    const runItem = page.getByRole("button", { name: "Run item", exact: true });
    // The browser has no chat host: every run there is a terminal run.
    await expect(runItem).toHaveAccessibleDescription("Terminal");
    const response = observeLaunch(page);
    await runItem.click();
    const launched = await response;
    expect(launched.request().postDataJSON().variables).not.toHaveProperty("host");
    expect((await launched.json()).errors).toBeUndefined();
    await assertTaskLaunch(page, request, item.id);
  });

  test("offers only ways out that can pass when Chat refuses Run item", { tag: "@case-ticket-chat-run-item-refusal" }, async ({ page, request }) => {
    const item = await prepareLaunch(page, request, "chat refusal");
    const sent = await refuseOnce(page, "CreateTerminalSession", [
      launchRefused("chat_host_unavailable"),
      launchRefused("chat_profile_unsupported"),
    ]);
    await page.getByRole("button", { name: "Run item", exact: true }).click();

    const hostDown = page.getByRole("alert").filter({ hasText: "Agent run could not be started" });
    await expect(hostDown).toContainText("Chat host is not running.");
    await expect(hostDown.getByRole("button", { name: "Retry" })).toBeVisible();
    await hostDown.getByRole("button", { name: "Retry" }).click();
    await expect(hostDown).toHaveCount(0);

    const profile = page.getByRole("alert").filter({ hasText: "Codex profile" });
    await expect(profile).toContainText("This stage uses a Codex profile, which Chat cannot run.");
    await expect(profile.getByRole("button", { name: "Retry" })).toHaveCount(0);
    const response = observeLaunch(page);
    await profile.getByRole("button", { name: "Run in terminal" }).click();
    expect((await (await response).json()).errors).toBeUndefined();
    expect(sent).toHaveLength(3);
    await expect(page.getByText("Agent run started.")).toBeVisible();
    await assertTaskLaunch(page, request, item.id);
  });

  test("keeps the Story in Ideas when Chat refuses Run now, and runs it on the terminal", { tag: "@case-ticket-chat-run-now-refusal" }, async ({ page, request }) => {
    const item = await prepareLaunch(page, request, "chat run now");
    const sent = await refuseOnce(page, "RunWorkTrackerWorkItemNow", [
      runNowRefused("chat_provider_unsupported", "provider gemini"),
    ]);
    await page.getByRole("button", { name: "Run now", exact: true }).click();

    const refused = page.getByRole("alert").filter({ hasText: "Run now could not be started" });
    await expect(refused).toContainText(
      "Chat runs only Claude and Codex agents; this stage uses another provider.",
    );
    await expect(page.getByTestId("status-row")).toContainText("Ideas");
    expect(sent[0]).not.toHaveProperty("host");

    const response = observeLaunch(page, "RunWorkTrackerWorkItemNow");
    await refused.getByRole("button", { name: "Run in terminal" }).click();
    expect((await (await response).json()).errors).toBeUndefined();
    expect(sent[1]).toMatchObject({ host: "terminal" });
    await expect(page.getByTestId("status-row")).toContainText("Implement");
    await assertTaskLaunch(page, request, item.id);
  });

  test("dismisses a Chat refusal without sending anything", { tag: "@case-ticket-chat-refusal-dismiss" }, async ({ page, request }) => {
    await prepareLaunch(page, request, "chat dismiss");
    const sent = await refuseOnce(page, "CreateTerminalSession", [
      launchRefused("chat_host_unavailable"),
    ]);
    await page.getByRole("button", { name: "Run item", exact: true }).click();
    const refused = page.getByRole("alert").filter({ hasText: "Chat host is not running." });
    await expect(refused).toBeVisible();
    await refused.getByRole("button", { name: "Dismiss" }).click();
    await expect(refused).toHaveCount(0);
    expect(sent).toHaveLength(1);
  });
});
