import type { Locator, Page } from "@playwright/test";

/** The box at the top of a ticket that starts an agent on it. */
export function startBox(page: Page): Locator {
  return page.getByRole("group", { name: "Start an agent" });
}

/** The box's main button, named for the ticket's current stage. */
export function runStageButton(page: Page): Locator {
  return startBox(page).getByRole("button", { name: /^Run (?!on: )/ });
}

/** Run now, in the ticket's ⋯ menu. */
export async function openRunNow(page: Page): Promise<Locator> {
  await page.getByTestId("issue-actions-trigger").click();
  return page.getByRole("menuitem", { name: "Run now without planning" });
}

export async function clickRunNow(page: Page): Promise<void> {
  await (await openRunNow(page)).click();
}
