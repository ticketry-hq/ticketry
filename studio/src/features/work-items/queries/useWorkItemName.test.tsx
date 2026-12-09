import { gql } from "@apollo/client";
import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, expect, it } from "vitest";
import { studioApolloClient } from "../../../shared/apollo/client";
import { useWorkItemName } from ".";

const ID = "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb";

function writeName(name: string): void {
  studioApolloClient().cache.writeFragment({
    fragment: gql`fragment WorkItemNameOnly on WorktrackerIssue { id name }`,
    data: { __typename: "WorktrackerIssue", id: ID.replace(/-/g, ""), name },
  });
}

beforeEach(async () => {
  await studioApolloClient().clearStore();
});

it("reads the name from a row the cache holds only in part, and follows it", async () => {
  // No children, project or timestamps: the row a list read leaves behind.
  writeName("Fix resize flicker");
  const { result } = renderHook(() => useWorkItemName(ID));
  expect(result.current).toBe("Fix resize flicker");
  act(() => writeName("Fix resize flicker on Retina"));
  await waitFor(() => expect(result.current).toBe("Fix resize flicker on Retina"));
});

it("gives null with no id or no cached row", () => {
  expect(renderHook(() => useWorkItemName(null)).result.current).toBeNull();
  expect(renderHook(() => useWorkItemName(ID)).result.current).toBeNull();
});
