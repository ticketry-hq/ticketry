import { waitFor } from "@testing-library/react";
import { afterEach, expect, it } from "vitest";

import { studioKeymapRegistry } from "../app/navigation/keymapRegistry";
import { refreshBoardPreferences } from "../app/startup/refreshBoardPreferences";
import { statusStreamFeed } from "../features/agents/status/stream/statusStreamFeed";
import { LoadInstantLaunchSettingDocument } from "../features/settings";
import { documentOperationName } from "../graphql-foundation/typedDocument";
import { studioApolloClient } from "../shared/apollo/client";
import { fixture, mountStudio } from "./seam";
import { statusFeedTransport, workItemChangedFact } from "./statusStreamFeedFixture";

const project = "project-1";

afterEach(() => {
  statusStreamFeed.stop();
  statusStreamFeed.resetCursors(project);
  studioKeymapRegistry.setOverrides([]);
});

it("[overhaul-950] refreshes this person's shortcuts and launch settings when a board fact arrives", async () => {
  const http = fixture();
  http.tree("module-1", { rootIds: [], children: {}, order: [] });
  const feed = statusFeedTransport();
  let host = "terminal";
  const setting = (key: string, value: unknown) => ({
    __typename: "KeybindingSetting",
    scope: "person:alex",
    key,
    value,
    updated_at: "2026-12-10T00:00:00Z",
  });
  const shortcut = {
    context: "global",
    actionId: "settings",
    chord: { key: ",", alt: false, control: false, meta: true, shift: false },
  };
  const graphQlExecute: typeof http.executeGraphQl = async (document, variables) => {
    switch (documentOperationName(document)) {
      case "LoadInstantLaunchSetting":
        return { instant_launch_setting: setting("instant_launch", { default_host: host }) } as never;
      case "LoadKeybindingSetting":
        return { keybinding_setting: setting("keybindings", [shortcut]) } as never;
      default:
        return http.executeGraphQl(document, variables);
    }
  };
  mountStudio({ http, graphQlExecute });
  await studioApolloClient().query({ query: LoadInstantLaunchSettingDocument });
  expect(studioKeymapRegistry.getOverrides()).toEqual([]);
  statusStreamFeed.start(project, { createProxy: feed.createProxy, onBoardPreferencesChanged: refreshBoardPreferences });
  await waitFor(() => expect(feed.ready()).toBe(true));

  host = "t3_thread";
  feed.send({
    ...workItemChangedFact(project, project),
    event_kind: "board_preferences.changed",
    subject_kind: "board_preferences",
    work_item_id: null,
    payload: { keys: ["keybindings", "instant_launch"] },
  });
  await waitFor(() => {
    expect(studioKeymapRegistry.getOverrides()).toEqual([shortcut]);
    expect(studioApolloClient().readQuery({ query: LoadInstantLaunchSettingDocument })
      ?.instant_launch_setting?.value).toEqual({ default_host: "t3_thread" });
  });
});
