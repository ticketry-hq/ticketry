import { expect, it, vi } from "vitest";

import { FakeMac } from "../../../data/testing/fakePhoneLink";
import { PhoneLinkError } from "../../../link/phoneLink";
import { trustWorktree } from "./trustWorktree";

const asked = (onPost: FakeMac["onPost"]) => {
  const mac = new FakeMac();
  mac.onPost = vi.fn(onPost);
  return { mac, answer: trustWorktree(mac.link, "ticket-1") };
};

it("names the ticket and leaves the folder to the Mac", async () => {
  const { mac, answer } = asked(() => ({ untrusted: [] }));
  await expect(answer).resolves.toEqual({ kind: "done" });
  expect(mac.posts).toEqual([{ path: "/worktrees/ticket-1/trust", body: {} }]);
});

it("says which agent may not work there, and what to do about it", async () => {
  const { answer } = asked(() => ({ untrusted: [
    { provider: "codex", denied: true, message: "It is set not to trust this folder." },
    { provider: "claude", denied: false, message: "Its settings cannot be read." },
  ] }));
  await expect(answer).resolves.toEqual({
    kind: "untrusted",
    message: "Codex is set not to trust it. Change that in Codex on your Mac. Claude: Its settings cannot be read.",
  });
});

it("tells a refusal, and asks for an update of a Mac that has no such call", async () => {
  const refuse = (reason: string) => asked(() => { throw new PhoneLinkError("refused", "", reason); }).answer;
  await expect(refuse("not_found")).resolves.toEqual({ kind: "untrusted", message: "Update Ticketry on your Mac." });
  await expect(refuse("provider_catalog_storage_failed")).resolves.toMatchObject({ kind: "untrusted" });
});

it("leaves silence to whoever asked", async () => {
  const lost = new PhoneLinkError("unreachable", "");
  await expect(asked(() => { throw lost; }).answer).rejects.toBe(lost);
});
