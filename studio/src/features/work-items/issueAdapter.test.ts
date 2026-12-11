import { describe, expect, it } from "vitest";

import { orderedWorkItems, workItemFromIssue } from "./issueAdapter";
import type { GeneratedWorkTrackerWorkItemFieldsFragment } from "./generated/workItems.documents";

// Exactly what the Rust `fractional_rank::rebalance(5)` allocates. Every case
// is mixed, so locale collation and byte order disagree on all of them.
const SERVER_RANKS = [
  "AKfKfKfKfKfKfKfKfKfK",
  "KfKfKfKfKfKfKfKfKfKf",
  "V",
  "fKfKfKfKfKfKfKfKfKfK",
  "pfKfKfKfKfKfKfKfKfKf",
];

function issue(
  rank: string,
  sequenceId: string | number,
): GeneratedWorkTrackerWorkItemFieldsFragment {
  return {
    id: `0000000000000000000000000000000${sequenceId}`,
    name: `Story ${sequenceId}`,
    project_id: "project",
    sequence_id: sequenceId,
    state_id: "state",
    state_revision: 1,
    description: "",
    workspace_tab_order: [],
    parent_id: "module",
    module_id: "module",
    sprint_id: null,
    is_archived: false,
    created_at: "2026-08-31T00:00:00",
    updated_at: "2026-08-31T00:00:00",
    rank,
    issue_type_id: "type",
    project: null,
    state_record: null,
    issue_type_record: null,
    children: { nodes: [] },
    blocked_by_edges: { nodes: [] },
    blocks_edges: { nodes: [] },
  } as unknown as GeneratedWorkTrackerWorkItemFieldsFragment;
}

describe("orderedWorkItems", () => {
  it("orders mixed-case rank keys the way the server does", () => {
    const rows = SERVER_RANKS.map(issue);
    const shuffled = [rows[3], rows[0], rows[4], rows[2], rows[1]];

    expect(orderedWorkItems(shuffled).map((item) => item.rank)).toEqual(
      SERVER_RANKS,
    );
  });

  it("breaks equal ranks by identity", () => {
    const rows = [
      { ...issue("V", 1), id: "00000000000000000000000000000003" },
      { ...issue("V", 2), id: "00000000000000000000000000000001" },
      { ...issue("V", 3), id: "00000000000000000000000000000002" },
    ];

    expect(orderedWorkItems(rows).map((item) => item.sequence_id)).toEqual([
      2, 3, 1,
    ]);
  });

  it("orders unranked items by exact ticket numbers above the JavaScript safe range", () => {
    const rows = [issue("", "9223372036854775808000001"), issue("", "99999"), issue("", "9223372036854775808000000")];
    expect(orderedWorkItems(rows).map((item) => item.sequence_id)).toEqual([
      "99999", "9223372036854775808000000", "9223372036854775808000001",
    ]);
  });
});


describe("Work Item sprint membership", () => {
  it("retains nullable canonical sprint identity through the adapter", () => {
    expect(workItemFromIssue(issue("V", 1)).sprint_id).toBeNull();
    expect(workItemFromIssue({
      ...issue("V", 1), sprint_id: "20000000000000000000000000000000",
    }).sprint_id).toBe("20000000-0000-0000-0000-000000000000");
  });
});
