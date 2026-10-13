import { fireEvent, screen, within } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import { ModalHost } from "../app/modal/ModalHost";
import { useModalStore } from "../app/modal/modalStore";
import { studioApolloClient } from "../shared/apollo/client";
import { EDITION, editionHas } from "../shared/config/edition";
import { fixture, mountStudio, workItem } from "./seam";

function mountStory() {
  const http = fixture();
  http.tree("module-1", { rootIds: ["story-1"], children: { "story-1": [] }, order: ["story-1"] });
  http.workItems([workItem({ id: "story-1", name: "Search saved notes" })]);
  mountStudio({ http, selectedTaskId: "story-1", graphQlExecution: true, children: <ModalHost /> });
  return http;
}

async function openGuide() {
  const details = await screen.findByRole("region", { name: "Details" });
  fireEvent.click(await within(details).findByRole("button", { name: "Story workflow guide" }));
  return screen.findByRole("dialog", { name: "Story workflow guide" });
}

describe("Pocock acceptance — Story workflow guide names the serial subtree action", () => {
  beforeEach(async () => {
    await studioApolloClient().cache.reset();
    useModalStore.setState({ modalStack: [] });
  });

  it("[CODING-2939] teaches Run subtree serially and its one-at-a-time order, never the parallel Run subtree", async () => {
    expect(EDITION).toBe("pocock");
    expect(editionHas("parallelSubtreeRuns")).toBe(false);
    const http = mountStory();
    const dialog = await openGuide();

    const controls = within(dialog).getByRole("region", { name: "Launch controls" });
    const runItem = within(controls).getByText("Run item").closest("li")!;
    expect(runItem).toHaveTextContent(
      "Run subtree serially is a separate action for a Story and its descendants",
    );
    expect(runItem).toHaveTextContent("one at a time");
    expect(controls.textContent!.split("Run subtree serially").join("")).not.toContain("Run subtree");
    expect(within(dialog).queryByRole("button", { name: /Run subtree/ })).toBeNull();
    expect(http.graphRunCount("story-1")).toBe(0);
  });
});
