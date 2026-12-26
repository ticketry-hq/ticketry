import { screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

import { button, renderDemoPhone, tap } from "../phone/demo/renderDemoPhone";
import { setWindowWidth, SIDEWAYS } from "../phone/demo/windowWidth";
import { demoGitOf } from "../phone/pad/demo/changes/demoChangesData";
import { DEMO_STORY } from "../phone/pad/demo/changes/demoCheckouts";
import { drawDiffsInTests } from "../phone/pad/demo/changes/drawDiffsInTests";

beforeEach(() => {
  localStorage.clear();
  setWindowWidth(SIDEWAYS);
  drawDiffsInTests();
});

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

it("[overhaul-1004] reports an abort on the Mac when the iPad lost the answer to Finish", async () => {
  const { mac } = renderDemoPhone(
    { screen: "changes", moduleId: "re", ticketId: DEMO_STORY },
    (demo) => { demo.situation.changes = "resolved"; },
  );
  const git = demoGitOf(mac);
  vi.spyOn(git, "perform").mockResolvedValueOnce({ kind: "silence" });
  vi.spyOn(git, "check").mockResolvedValueOnce("aborted");
  await waitFor(() => expect(button("Finish merge…")).toBeEnabled());
  tap(button("Finish merge…"));
  tap(within(await screen.findByRole("dialog")).getByRole("button", { name: "Finish merge" }));
  const status = screen.getByRole("status", { name: "Git on your Mac" });
  await waitFor(() => expect(status).toHaveTextContent("The merge was already aborted."));
  expect(within(status).queryByRole("button", { name: "Retry" })).toBeNull();
});
