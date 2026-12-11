import type { Page } from "@playwright/test";

/** Add a fixture adapter at the browser runtime boundary of the Vite stack. */
export async function wrapBrowserRuntime(page: Page, fixtureModule: string) {
  await page.route(/\/src\/runtime\/browserRuntime\.ts(?:\?.*)?$/, async (route) => {
    const response = await route.fetch();
    const source = await response.text();
    const declaration = "export function createBrowserRuntime(";
    if (!source.includes(declaration)) throw new Error("Browser runtime export unavailable in the development adapter.");
    await route.fulfill({
      response,
      body: source.replace(declaration, "function originalBrowserRuntime(") + fixtureModule,
    });
  });
}
