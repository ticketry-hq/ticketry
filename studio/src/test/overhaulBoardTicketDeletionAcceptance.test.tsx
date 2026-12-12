import { screen, waitFor } from "@testing-library/react";
import { afterEach, expect, it } from "vitest";

import { statusStreamFeed } from "../features/agents/status/stream/statusStreamFeed";
import { getWorkItemSnapshot } from "../features/work-items";
import { fixture, mountStudio, workItem } from "./seam";
import { statusFeedTransport, workItemChangedFact } from "./statusStreamFeedFixture";

const projectId = "project-1";
const moduleId = "module-1";
const ticketId = "story-1";
const name = "Deleted on another Mac";

afterEach(() => {
  statusStreamFeed.stop();
  statusStreamFeed.resetCursors(projectId);
});

it("[overhaul-999] clears an open ticket when a board deletion fact arrives", async () => {
  const http = fixture();
  http.tree(moduleId, { rootIds: [ticketId], children: { [ticketId]: [] }, order: [ticketId] });
  http.workItems([workItem({ id: ticketId, name })]);
  mountStudio({ http, selectedTaskId: ticketId });

  const story = await screen.findByRole("treeitem", { name: new RegExp(name) });
  expect(screen.getByTestId("issue-name")).toHaveTextContent(name);
  const feed = statusFeedTransport();
  statusStreamFeed.start(projectId, { createProxy: feed.createProxy });
  await waitFor(() => expect(feed.ready()).toBe(true));

  http.tree(moduleId, { rootIds: [], children: {}, order: [] });
  feed.send({
    ...workItemChangedFact(projectId, ticketId, { changeKind: "deleted", membershipChanged: true }),
    event_kind: "work_item.deleted",
  });

  await waitFor(() => {
    expect(story).not.toBeInTheDocument();
    expect(screen.queryByTestId("issue-name")).not.toBeInTheDocument();
    expect(getWorkItemSnapshot(ticketId)).toBeUndefined();
  });
});
