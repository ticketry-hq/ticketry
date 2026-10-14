import { afterEach, expect, it, vi } from "vitest";
import { createWorkItemInvalidator } from "../features/agents/status/stream/workItemInvalidation";
import { resetStudioApolloClient, studioApolloClient } from "../shared/apollo/client";
import { installScriptedGraphQlTransport } from "./scriptedGraphQlTransport";
import {
  cachedIssue, cachedModuleIds, issueRow, moduleOpenData, workItemData,
  WorkTrackerModuleOpenDocument, WorkTrackerWorkItemDocument,
} from "./workItemCacheFixtures";

afterEach(async () => { await resetStudioApolloClient(); });

it("[overhaul-920] external facts read a fresh task and module while older snapshots remain in flight", async () => {
  const transport = installScriptedGraphQlTransport();
  const client = studioApolloClient();
  const stale = issueRow("item-1", { name: "Before MCP edit" });
  const fresh = issueRow("item-1", { name: "After MCP edit", state_revision: 2 });
  const olderItem = transport.holdNext("WorkTrackerWorkItem");
  const olderModule = transport.holdNext("WorkTrackerModuleOpen");
  transport.answer("WorkTrackerWorkItem", workItemData(fresh))
    .answer("WorkTrackerModuleOpen", moduleOpenData([fresh]));
  const oldReads = [
    client.query({ query: WorkTrackerWorkItemDocument, variables: { id: "item-1" }, fetchPolicy: "network-only" }),
    client.query({ query: WorkTrackerModuleOpenDocument, variables: { moduleId: "module-1" }, fetchPolicy: "network-only" }),
  ];
  await Promise.all([olderItem.reached, olderModule.reached]);
  const invalidator = createWorkItemInvalidator();
  try {
    invalidator.record({ family: "work_item", workItemId: "item-1", projectId: null,
      moduleId: "module-1", itemKind: "task", removed: false, membershipChanged: true, occurredAt: null });
    invalidator.flush();
    await vi.waitFor(() => {
      expect(transport.operationNames().filter((name) => name === "WorkTrackerWorkItem")).toHaveLength(2);
      expect(transport.operationNames().filter((name) => name === "WorkTrackerModuleOpen")).toHaveLength(2);
      expect(cachedIssue("item-1")?.name).toBe("After MCP edit");
    });
  } finally {
    olderItem.answer(workItemData(stale));
    olderModule.answer(moduleOpenData([stale]));
    await Promise.all(oldReads);
    invalidator.cancel();
  }
  expect(cachedIssue("item-1")?.name).toBe("After MCP edit");
  expect(cachedModuleIds("module-1")).toEqual(["item-1"]);
});
