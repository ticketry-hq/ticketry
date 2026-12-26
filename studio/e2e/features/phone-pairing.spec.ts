import { expect, test, type Page } from "@playwright/test";
import { featureSuite } from "./featureSuite";

// Browser development never runs the supervised chat host, so the browser
// reaches only the entry point and the desktop-only state. Every pairing,
// route and revoke cell is desktop-only (docs/feature-map/phone-pairing.md).

async function openPhoneSettings(page: Page) {
  await page.goto("/");
  await expect(page.getByTestId("module-workspace-region")).toBeVisible();
  await page.getByRole("button", { name: "Open Settings" }).click();
  const dialog = page.getByRole("dialog", { name: "Studio settings" });
  await expect(dialog).toBeVisible();
  const tab = dialog.getByRole("tablist", { name: "Settings sections" }).getByRole("tab", { name: "Phone and iPad", exact: true });
  await tab.click();
  await expect(tab).toHaveAttribute("aria-selected", "true");
  return dialog;
}

featureSuite("phone-pairing", { isolation: "suite" }, () => {
  test("opens Phone from the Settings sections", { tag: "@case-phone-pairing-open-from-settings" }, async ({ page }) => {
    const dialog = await openPhoneSettings(page);
    const region = dialog.getByRole("region", { name: "Phone and iPad" });
    await expect(region).toBeVisible();
    await expect(region.getByRole("heading", { name: "Phone and iPad", level: 2 })).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(dialog).toHaveCount(0);
  });

  test("says phone pairing needs the desktop app and asks the desktop for nothing", { tag: "@case-phone-pairing-browser-desktop-only" }, async ({ page }) => {
    const phoneRequests: string[] = [];
    // Vite serves the panel's own modules; only a phone command or event counts.
    page.on("request", (request) => {
      const body = request.postData() ?? "";
      if (/phone_(access|pairing|device)|phone-connect-status/.test(request.url() + body)) phoneRequests.push(request.url());
    });
    const dialog = await openPhoneSettings(page);
    const region = dialog.getByRole("region", { name: "Phone and iPad" });
    await expect(region).toContainText("Phone pairing needs the Ticketry desktop app.");
    await expect(region.getByRole("button", { name: "Show pairing code" })).toHaveCount(0);
    await expect(region.getByRole("img")).toHaveCount(0);
    await expect(region.getByRole("radiogroup")).toHaveCount(0);
    await expect(region.getByRole("alert")).toHaveCount(0);
    expect(phoneRequests).toEqual([]);
  });
});
