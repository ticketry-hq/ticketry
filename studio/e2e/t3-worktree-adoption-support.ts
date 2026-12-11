import { expect, type Page } from "@playwright/test";
import { availableWorktree, linkedWorktree, taskId, t3Preview, type FixtureStatus } from "../src/test/t3WorktreeAdoptionFixture";

export async function verifyT3WorktreeAdoption(page: Page) {
  let status: FixtureStatus = availableWorktree;
  const writes: Array<{ command: string; args?: Record<string, unknown> }> = [];
  const chat = "t3-review-thread";
  await page.exposeFunction("readWorktreeFixture", () => status);
  await page.exposeFunction("invokeWorktreeFixture", (command: string, args?: Record<string, unknown>) => {
    if (command === "desktop_preview_t3_worktree_adoption") return t3Preview;
    writes.push({ command, args });
    if (command === "desktop_adopt_t3_worktree") return status = linkedWorktree;
    if (command === "desktop_unlink_t3_worktree") return status = availableWorktree;
    throw new Error(`Unexpected command ${command}`);
  });
  await page.route("**/t3-worktree-adoption-fixture", (route) => route.fulfill({
    contentType: "text/html",
    body: `<!doctype html><html lang="en" class="dark"><head>
      <meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
      <link rel="stylesheet" href="/src/app/styles/tailwind.css">
      <script type="module">
        import refresh from "/@react-refresh";
        refresh.injectIntoGlobalHook(window);
        window.$RefreshReg$ = () => {};
        window.$RefreshSig$ = () => type => type;
        window.__vite_plugin_react_preamble_installed__ = true;
      </script>
      <script type="module" src="/src/test/t3WorktreeAdoptionBrowser.tsx"></script>
      </head><body><div id="root"></div></body></html>`,
  }));
  await page.goto("/t3-worktree-adoption-fixture");
  const entry = page.getByRole("button", { name: "Adopt from T3 Code…" });
  await expect(page.getByRole("button", { name: "+ Worktree" })).toBeVisible();
  await entry.focus();
  await page.keyboard.press("Enter");
  const adoption = page.getByRole("dialog", { name: "Adopt from T3 Code" });
  const field = adoption.getByRole("textbox", { name: "T3 Code link or thread ID" });
  await expect(field).toBeFocused();
  await expect(adoption.getByRole("button", { name: "Check chat" })).toBeDisabled();
  await field.fill(chat);
  await page.keyboard.press("Enter");
  await expect(adoption.getByText(t3Preview.chatTitle)).toBeVisible();
  await expect(adoption.getByText(t3Preview.checkoutPath)).toBeVisible();
  await expect(adoption.getByText(t3Preview.branch, { exact: true })).toBeVisible();
  expect(writes).toHaveLength(0);
  await page.keyboard.press("Escape");
  await expect(entry).toBeFocused();

  await entry.click();
  await field.fill(chat);
  await adoption.getByRole("button", { name: "Check chat" }).click();
  await adoption.getByRole("button", { name: "Adopt", exact: true }).click();
  await expect(page.getByText("Linked from T3 Code")).toBeVisible();
  await expect(adoption).toHaveCount(0);
  const details = page.getByRole("button", { name: "Show worktree details" });
  await expect(details).toBeFocused();
  await details.click();
  await expect(page.getByRole("button", { name: "Discard", exact: true })).toHaveCount(0);
  await page.getByRole("button", { name: "Unlink worktree" }).click();
  const unlink = page.getByRole("dialog", { name: "Unlink worktree" });
  await expect(unlink.getByText(/branch and files stay/)).toBeVisible();
  await expect(unlink.getByRole("button", { name: "Cancel" })).toBeFocused();
  await unlink.getByRole("button", { name: "Unlink", exact: true }).click();
  await expect(entry).toBeFocused();
  await expect(page.getByText("Linked from T3 Code")).toHaveCount(0);
  expect(writes).toEqual([
    { command: "desktop_adopt_t3_worktree", args: {
      taskId, chat, expectedCheckoutPath: t3Preview.checkoutPath, expectedBranch: t3Preview.branch,
      expectedHead: t3Preview.head, operationId: expect.any(String),
    } },
    { command: "desktop_unlink_t3_worktree", args: { taskId, operationId: expect.any(String) } },
  ]);
}
