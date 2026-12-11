import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";

import { statusStreamFeed } from "../features/agents/status/stream/statusStreamFeed";
import { refreshWorkItemAttachments } from "../features/work-items/queries/useWorkItemAttachments";
import { documentOperationName } from "../graphql-foundation/typedDocument";
import { dialog } from "../state/clientStore";
import { fixture, mountStudio, workItem } from "./seam";
import { statusFeedTransport, workItemChangedFact } from "./statusStreamFeedFixture";

const project = "project-1";
const ticket = "story-1";

afterEach(() => {
  statusStreamFeed.stop();
  statusStreamFeed.resetCursors(project);
  vi.restoreAllMocks();
});

it("[overhaul-954] refreshes the open ticket when attachments arrive or are removed", async () => {
  const http = fixture();
  http.tree("module-1", { rootIds: [ticket], children: { [ticket]: [] }, order: [ticket] });
  http.workItems([workItem({ id: ticket, name: "Attachment ticket" })]);
  http.attachments(ticket, []);
  let removed = 0;
  const graphQlExecute: typeof http.executeGraphQl = async (document, variables) => {
    if (documentOperationName(document) === "DeleteWorkTrackerAttachment") {
      removed += 1;
      http.attachments(ticket, []);
      return { delete_attachment: true } as never;
    }
    return http.executeGraphQl(document, variables);
  };
  mountStudio({ http, selectedTaskId: ticket, graphQlExecute });
  const details = await screen.findByRole("region", { name: "Details" });
  expect(within(details).queryByTestId("attachments")).toBeNull();
  const feed = statusFeedTransport();
  statusStreamFeed.start(project, { createProxy: feed.createProxy, onAttachmentsChanged: refreshWorkItemAttachments });
  await waitFor(() => expect(feed.ready()).toBe(true));
  const fact = {
    ...workItemChangedFact(project, ticket),
    event_kind: "attachments.changed",
    payload: { workItemId: ticket },
  };
  http.attachments(ticket, [{
    id: "attachment-1", issue: ticket, filename: "screenshot.png", mime_type: "image/png",
    size: 256, url: "/media/screenshot.png", created_at: "2026-12-10T00:00:00Z",
  }]);
  feed.send(fact);
  expect(await within(details).findByRole("link", { name: /screenshot.png/ })).toBeVisible();

  http.attachments(ticket, []);
  feed.send({ ...fact, cursor: fact.cursor + 1, event_id: "attachment-removed" });
  await waitFor(() => expect(within(details).queryByTestId("attachments")).toBeNull());

  http.attachments(ticket, [{
    id: "attachment-2", issue: ticket, filename: "keep-or-remove.png", mime_type: "image/png",
    size: 320, url: "/media/keep-or-remove.png", created_at: "2026-12-10T00:00:00Z",
  }]);
  feed.send({ ...fact, cursor: fact.cursor + 2, event_id: "attachment-new" });
  const button = await within(details).findByRole("button", { name: "Remove keep-or-remove.png" });
  const confirm = vi.spyOn(dialog, "confirm").mockResolvedValueOnce(false).mockResolvedValueOnce(true);
  fireEvent.click(button);
  await waitFor(() => expect(confirm).toHaveBeenCalledTimes(1));
  expect(removed).toBe(0);
  fireEvent.click(button);
  await waitFor(() => expect(within(details).queryByTestId("attachments")).toBeNull());
  expect(removed).toBe(1);
});

it("[overhaul-985] names an attachment that stayed on its Mac because it exceeds 50 MB", async () => {
  const http = fixture();
  http.tree("module-1", { rootIds: [ticket], children: { [ticket]: [] }, order: [ticket] });
  http.workItems([workItem({ id: ticket, name: "Attachment ticket" })]);
  http.ticketHistory(ticket, [{
    id: "oversized-attachment", kind: "file_too_large", occurredAt: "2026-12-10T10:35:00.000Z",
    field: "attachment:screen-recording.mov", winningValue: 50_000_001, replacedValue: null,
    winningMacId: "office", winningMacName: "Office Mac", winningPersonLabel: "Alex",
    replacedMacId: null, replacedMacName: null, replacedPersonLabel: null,
  }]);
  mountStudio({ http, selectedTaskId: ticket });
  const history = await screen.findByRole("region", { name: "Ticket history" });
  fireEvent.click(within(history).getByRole("button", { name: "History" }));
  const list = await within(history).findByRole("list", { name: "History" });
  expect(list).toHaveTextContent(
    "Attachment screen-recording.mov stayed on Alex · Office Mac because it exceeds 50 MB.",
  );
  expect(list).not.toHaveTextContent("attachment:");
});
