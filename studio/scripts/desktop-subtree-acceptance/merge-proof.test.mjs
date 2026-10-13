import assert from "node:assert/strict";
import test from "node:test";
import { fastForwardCampaignViolations } from "./merge-proof.mjs";

test("two FIFO integrations form a fast-forward chain ending at the module HEAD", () => {
  assert.deepEqual(fastForwardCampaignViolations({ initialHead: "base", finalHead: "b", integrations: [
    { childId: "a", requestedAt: "01", integratedRange: "base..a", parents: ["base"] },
    { childId: "b", requestedAt: "02", integratedRange: "a..b", parents: ["a"] },
  ] }), []);
});
test("reversed queue order, a merge commit and a stale final HEAD fail the proof", () => {
  const violations = fastForwardCampaignViolations({ initialHead: "base", finalHead: "a", integrations: [
    { childId: "b", requestedAt: "02", integratedRange: "base..b", parents: ["base", "other"] },
    { childId: "a", requestedAt: "01", integratedRange: "b..a", parents: ["b"] },
  ] });
  assert.ok(violations.some((v) => v.includes("FIFO")));
  assert.ok(violations.some((v) => v.includes("single parent")));
  assert.ok(fastForwardCampaignViolations({initialHead:"base", finalHead:"stale", integrations:[
    { childId:"a", requestedAt:"01", integratedRange:"base..a", parents:["base"] },
  ]}).some((v) => v.includes("HEAD")));
});
