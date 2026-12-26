import { act, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { usePhoneSession } from "../../../data/phoneSession";
import { connectedPhone, type ConnectedPhone } from "../../../data/testing/connectedPhone";
import { MacRefusal } from "../../../data/testing/fakePhoneLink";
import { rawId, sampleId } from "../../../data/testing/sampleProject";
import { PhoneLinkError } from "../../../link/phoneLink";
import type { ChangesData } from "./changesData";
import type { GitRequest } from "./gitAction";
import { liveChangesData } from "./liveChangesData";

const ticketId = sampleId("ticket", 1);
const checkout = { moduleId: sampleId("module", 1), ticketId };
const lost = () => new PhoneLinkError("unreachable", "");

let phone: ConnectedPhone;
let data: ChangesData;
/** What Git on the Mac looks like; a test moves it on. */
let git: { head: string; dirty: boolean; commits: number; url: string | null };

const preview = () => ({
  __typename: "WorktreeMergePreviewView",
  source_branch: "wt/1", source_commit: "aaaaaaaaaa", destination_branch: "main", destination_commit: git.head,
  destination_checkout: "/folder", destination_checkout_identity: "id", confirmation_token: `token-${git.head}`,
  ready: true, blocker: null, reason: null, requires_destination_selection: false,
  destinations: [
    { __typename: "D", branch: "main", checkout: "/folder" },
    { __typename: "D", branch: "wt/1", checkout: "/tree" },
    { __typename: "D", branch: "elsewhere", checkout: null },
  ],
});
const changes = () => ({
  __typename: "WorktreeChangesView", task_id: rawId("ticket", 1), top_level_task_id: rawId("ticket", 1), is_shared: false,
  base_commit: "b", committed_count: git.commits, pull_request_url: git.url, pull_request_creation_eligible: git.commits > 0,
  work_item_done: false, closure_failure: null,
  cleanup: { __typename: "C", eligible: false, blocker: null, reason: null },
  pull_request: null, clean: !git.dirty, dirty: git.dirty, unpushed_count: git.commits, truncated: false,
  files: [{ __typename: "F", path: "a.png", previous_path: null, status: "added", binary: true, insertions: 0, deletions: 0 }],
  insertions: 0, deletions: 0,
});
const status = () => ({
  __typename: "WorktreeStatusView", kind: "worktree", task_id: rawId("ticket", 1), top_level_task_id: rawId("ticket", 1),
  is_shared: false, adopted_from_t3: false, branch: "wt/1", base_branch: "main", base_commit: "b", path: "/tree",
  state: "active", clean: true, dirty: git.dirty, ahead: git.commits, behind: 0, conflict: false, checkout_present: true,
  ephemeral: false, reason: null,
});

beforeEach(async () => {
  localStorage.clear();
  git = { head: "bbbbbbbbbb", dirty: true, commits: 2, url: null };
  phone = await connectedPhone();
  Object.assign(phone.mac.answers, {
    WorktreeMergePreview: () => ({ worktree_merge_preview: preview() }),
    WorktreeChanges: () => ({ worktree_changes: changes() }),
    WorktreeStatus: () => ({ worktree_status: status() }),
    WorktreeMergeRecovery: () => ({ worktree_merge_recovery: null }),
  });
  data = liveChangesData({ link: phone.mac.link, session: phone.session });
});
afterEach(() => {
  phone.stop();
  vi.restoreAllMocks();
});

describe("the merge preview", () => {
  const open = async () => {
    const view = renderHook(({ stamp }) => data.useMergePreview(ticketId, null, stamp), { initialProps: { stamp: "working" } });
    const token = () => (view.result.current.read.status === "ready" ? view.result.current.read.value.token : null);
    await waitFor(() => expect(view.result.current.current).toBe(true));
    return { ...view, token };
  };

  it("offers only the other branches that are checked out", async () => {
    const { result } = await open();
    expect(result.current.read).toMatchObject({ value: { destinations: ["main"], folder: "/folder", ready: true } });
  });

  it("is out of date from a lost connection until it is read again", async () => {
    const { result, token } = await open();
    act(() => usePhoneSession.setState({ connection: { state: "offline", since: "2026-08-22T10:06:00Z" } }));
    expect(result.current.current).toBe(false);
    expect(token()).toBe("token-bbbbbbbbbb");
    git.head = "cccccccccc";
    act(() => usePhoneSession.setState({ connection: { state: "live" } }));
    expect(result.current.current).toBe(false);
    await waitFor(() => expect(result.current.current).toBe(true));
    expect(token()).toBe("token-cccccccccc");
  });

  it("is read again on coming back to the app and when the ticket's agent ends", async () => {
    const { result, token, rerender } = await open();
    const look = vi.spyOn(document, "visibilityState", "get");
    look.mockReturnValue("hidden");
    act(() => void document.dispatchEvent(new Event("visibilitychange")));
    expect(result.current.current).toBe(false);
    git.head = "cccccccccc";
    look.mockReturnValue("visible");
    act(() => void document.dispatchEvent(new Event("visibilitychange")));
    await waitFor(() => expect(token()).toBe("token-cccccccccc"));
    await waitFor(() => expect(result.current.current).toBe(true));

    git.head = "dddddddddd";
    rerender({ stamp: "" });
    expect(result.current.current).toBe(false);
    await waitFor(() => expect(token()).toBe("token-dddddddddd"));
  });

  it("that failed says it is being read again, and asks the Mac once however often it is tapped", async () => {
    phone.mac.answers.WorktreeMergePreview = () => { throw lost(); };
    const { result } = renderHook(() => data.useMergePreview(ticketId, null, ""));
    await waitFor(() => expect(result.current.read.status).toBe("failed"));
    phone.mac.answers.WorktreeMergePreview = () => ({ worktree_merge_preview: preview() });
    const before = phone.mac.count("WorktreeMergePreview");
    act(() => {
      result.current.again();
      result.current.again();
    });
    expect(result.current).toMatchObject({ read: { status: "loading" }, problem: null, current: false });
    act(() => result.current.again());
    await waitFor(() => expect(result.current.current).toBe(true));
    expect(phone.mac.count("WorktreeMergePreview")).toBe(before + 1);
  });

  it("that cannot be read again stays on screen, out of date, with the reason", async () => {
    const { result, token } = await open();
    phone.mac.answers.WorktreeMergePreview = () => { throw lost(); };
    act(() => result.current.again());
    await waitFor(() => expect(result.current.problem).toBe("Your Mac did not answer."));
    expect(result.current.current).toBe(false);
    expect(token()).toBe("token-bbbbbbbbbb");
  });
});

describe("a refresh", () => {
  it("reads the files, the open diff, the worktree and the merge together", async () => {
    let line = "+one";
    phone.mac.answers.WorktreeFileDiff = () => ({
      worktree_file_diff: { __typename: "Diff", path: "a.png", status: "modified", binary: false, truncated: false, patch: line },
    });
    const view = renderHook(() => ({
      changes: data.useChanges(checkout, ""),
      diff: data.useDiff(checkout, "a.png", ""),
      worktree: data.useWorktree(ticketId, ""),
      preview: data.useMergePreview(ticketId, null, ""),
      conflict: data.useConflict(ticketId, ""),
    }));
    const all = () => Object.values(view.result.current);
    await waitFor(() => expect(all().every(({ current }) => current)).toBe(true));
    // The same counts, another line, and a commit: nothing the board would announce.
    line = "+two";
    git = { ...git, commits: 3, head: "cccccccccc" };
    act(() => data.refresh());
    expect(all().some(({ current }) => current)).toBe(false);
    await waitFor(() => expect(all().every(({ current }) => current)).toBe(true));
    expect(view.result.current).toMatchObject({
      diff: { read: { value: { patch: "+two" } } },
      worktree: { read: { value: { ahead: 3 } } },
      preview: { read: { value: { token: "token-cccccccccc" } } },
    });
  });
});

describe("a discard", () => {
  const discard = (confirmed: { dirty: boolean; ahead: number }): GitRequest => ({ checkout, action: "discardWorktree", confirmed });
  beforeEach(() => {
    phone.mac.answers.WorktreeDiscard = () => ({
      worktree_discard: { __typename: "D", removed: true, reason: null, status: { ...status(), kind: "none" } },
    });
  });

  it("deletes nothing when more would be lost than was confirmed", async () => {
    git.commits = 3;
    data.git.start(discard({ dirty: true, ahead: 2 }));
    await waitFor(() => expect(data.git.read(ticketId)).toMatchObject({ step: "refused", outOfDate: true }));
    expect(phone.mac.count("WorktreeDiscard")).toBe(0);
    data.git.start(discard({ dirty: true, ahead: 3 }));
    await waitFor(() => expect(data.git.read(ticketId)?.step).toBe("done"));
    expect(phone.mac.count("WorktreeDiscard")).toBe(1);
  });

  it("is not sent to a Mac that cannot say what would be lost", async () => {
    phone.mac.answers.WorktreeStatus = () => { throw new MacRefusal("worktree_unavailable"); };
    data.git.start(discard({ dirty: true, ahead: 2 }));
    await waitFor(() => expect(data.git.read(ticketId)?.step).toBe("refused"));
    expect(phone.mac.count("WorktreeDiscard")).toBe(0);
  });
});

describe("Git work", () => {
  const step = () => data.git.read(ticketId)?.step;
  const merge: GitRequest = { checkout, action: "merge", destination: "main", destinationCommit: "bbbbbbbbbb", token: "token-bbbbbbbbbb" };

  it("trusts a new worktree also when the answer to its creation is lost", async () => {
    let made = false;
    phone.mac.answers.WorktreeCreate = () => {
      if (made) return { worktree_create: status() };
      made = true;
      throw lost();
    };
    phone.mac.onPost = () => ({ untrusted: [] });
    data.git.start({ checkout, action: "createWorktree" });
    await waitFor(() => expect(step()).toBe("done"));
    const ids = phone.mac.calls.filter(({ name }) => name === "WorktreeCreate").map(({ variables }) => variables.operationId);
    expect(ids).toEqual([ids[0], ids[0]]);
    expect(phone.mac.posts).toEqual([{ path: `/worktrees/${rawId("ticket", 1)}/trust`, body: {} }]);
  });

  it("sends the token of the preview that was confirmed, and calls a refused one out of date", async () => {
    phone.mac.answers.WorktreeMerge = () => { throw new MacRefusal("worktree_merge_preview_stale"); };
    data.git.start(merge);
    await waitFor(() => expect(data.git.read(ticketId)).toMatchObject({ step: "refused", outOfDate: true }));
    expect(phone.mac.calls.filter(({ name }) => name === "WorktreeMerge")).toEqual([{
      name: "WorktreeMerge",
      variables: { taskId: rawId("ticket", 1), operationId: expect.any(String), destinationBranch: "main", confirmationToken: "token-bbbbbbbbbb" },
    }]);
  });

  it("has everything on screen read again afterwards", async () => {
    const view = renderHook(() => data.useChanges(checkout, ""));
    await waitFor(() => expect(view.result.current.read).toMatchObject({ value: { offers: ["commit", "push", "createPullRequest"] } }));
    expect(view.result.current.read).toMatchObject({ value: { files: [{ insertions: null }] } });
    phone.mac.answers.WorktreeCommit = () => {
      git = { ...git, dirty: false, commits: 3 };
      return { worktree_commit: { __typename: "R", operation_id: "o", subject: "s", message_source: "m", head_commit: "h", dirty: false, unpushed_count: 3, uncommitted_work_excluded: false } };
    };
    act(() => data.git.start({ checkout, action: "commit" }));
    await waitFor(() => expect(view.result.current.read).toMatchObject({ value: { commits: 3, offers: ["push", "createPullRequest"] } }));
  });

  it("that got no answer waits for the Mac and finds that it was done", async () => {
    const view = renderHook(() => data.useChanges(checkout, ""));
    await waitFor(() => expect(view.result.current.current).toBe(true));
    phone.mac.answers.WorktreeCommit = () => {
      usePhoneSession.setState({ connection: { state: "offline", since: "2026-08-22T10:06:00Z" } });
      throw lost();
    };
    act(() => data.git.start({ checkout, action: "commit" }));
    await waitFor(() => expect(step()).toBe("checking"));
    git = { ...git, dirty: false, commits: 3 };
    act(() => usePhoneSession.setState({ connection: { state: "live" } }));
    await waitFor(() => expect(step()).toBe("done"));
    expect(phone.mac.count("WorktreeCommit")).toBe(1);
  });

  it("that did not happen is offered again under the same operation id", async () => {
    const view = renderHook(() => data.useChanges(checkout, ""));
    await waitFor(() => expect(view.result.current.current).toBe(true));
    let answers = false;
    phone.mac.answers.WorktreeCreatePullRequest = () => {
      if (!answers) throw lost();
      return { worktree_pull_request_create: { __typename: "P", operation_id: "o", url: "https://example.com/1", title: "t", body: "b", message_source: "m", branch: "wt/1", base_branch: "main", pushed: true, uncommitted_work_excluded: false } };
    };
    data.git.start({ checkout, action: "createPullRequest" });
    await waitFor(() => expect(step()).toBe("not_done"));
    answers = true;
    data.git.retry(ticketId);
    await waitFor(() => expect(data.git.read(ticketId)).toMatchObject({ step: "done", url: "https://example.com/1" }));
    const ids = phone.mac.calls.filter(({ name }) => name === "WorktreeCreatePullRequest").map(({ variables }) => variables.operationId);
    expect(ids).toEqual([ids[0], ids[0]]);
  });
});
