import { fireEvent, screen, waitFor } from "@testing-library/react";
import { expect, it } from "vitest";
import { BackgroundSettingPanel } from "../features/settings/background/BackgroundSettingPanel";
import { documentOperationName } from "../graphql-foundation/typedDocument";
import { fixture, mountStudio } from "./seam";

it("[overhaul-952] saves the background switch and keeps its last committed value on failure", async () => {
  const http = fixture();
  http.tree("module-1", { rootIds: [], children: {}, order: [] });
  let saved = false;
  let reject = false;
  const row = () => ({
    __typename: "KeybindingSetting", scope: "host", key: "keep_running_in_background",
    value: saved, updated_at: "2026-12-10T00:00:00Z",
  });
  mountStudio({
    http,
    children: <BackgroundSettingPanel />,
    graphQlExecute: async (document, variables) => {
      switch (documentOperationName(document)) {
        case "LoadBackgroundSetting":
          return { background_setting: null } as never;
        case "UpdateBackgroundSetting":
          if (reject) throw new Error("write failed");
          saved = (variables as { enabled: boolean }).enabled;
          return { update_background_setting: row() } as never;
        default:
          return http.executeGraphQl(document, variables);
      }
    },
  });
  const toggle = await screen.findByRole("switch", { name: "Keep Ticketry running in the background" });
  await waitFor(() => expect(toggle).not.toHaveAttribute("aria-disabled"));
  expect(toggle).not.toBeChecked();
  fireEvent.click(toggle);
  await waitFor(() => expect(toggle).toBeChecked());
  expect(saved).toBe(true);
  await waitFor(() => expect(toggle).not.toHaveAttribute("aria-disabled"));
  reject = true;
  fireEvent.click(toggle);
  expect(await screen.findByText("The background setting could not be saved.")).toBeVisible();
  expect(toggle).toBeChecked();
  expect(saved).toBe(true);
});
