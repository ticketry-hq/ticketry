import type { ChangesPlace } from "../../navigation/navigationStack";
import type { ChangesSituation } from "../../pad/demo/changes/demoCheckouts";
import type { DemoMac } from "../demoMac";
import type { DemoScenario } from "../demoScenarios";
import { demoId } from "../demoTickets";

const story = demoId(949);
const review: ChangesPlace = { screen: "changes", moduleId: "re", ticketId: story };
const details = { screen: "ticket", ticketId: story } as const;

const show = (situation: ChangesSituation) => (mac: DemoMac) => {
  mac.situation.changes = situation;
};
/** Changes of the usual Story in this situation, with these buttons pressed. */
const changes = (situation: ChangesSituation, ...press: string[]): DemoScenario =>
  ({ at: review, arrange: show(situation), press });

/** Reading what is loaded goes on while the Mac is away. */
const goAway = (mac: DemoMac) => {
  show("ready")(mac);
  mac.change({ connection: { state: "offline", since: new Date(Date.now() - 600_000).toISOString() } });
};

export const CHANGES_SCENARIOS = {
  changes: changes("uncommitted"),
  "changes-ready": changes("ready"),
  "changes-module": { at: { ...review, ticketId: null } },
  "changes-checkouts": changes("ready", "Other checkout"),
  "changes-raw": changes("ready", "Raw patch"),
  "changes-odd-files": changes("odd-files"),
  "changes-none": changes("nothing-changed"),
  "changes-no-worktree": changes("no-worktree"),
  "changes-unreadable": changes("unreadable"),
  "changes-gone-file": { at: { ...review, file: "src/cookbooks/oldMenu.ts" }, arrange: show("ready") },
  "changes-committing": changes("never-answers"),
  "changes-ask-push": changes("ready", "Push…"),
  "changes-push-refused": changes("push-refused", "Push…", "Push"),
  "changes-ask-pull-request": changes("uncommitted", "Pull request…"),
  "changes-pull-request": changes("pull-request"),
  "changes-merged-pull-request": changes("merged-pull-request"),
  "changes-ask-remove": changes("merged-pull-request", "Remove worktree…"),
  "changes-merge": changes("ready", "Merge…"),
  "changes-merge-moved": changes("moved-meanwhile", "Merge…"),
  "changes-merge-branch": changes("choose-branch", "Merge…"),
  "changes-conflict": changes("conflict"),
  "changes-conflict-resolved": changes("resolved"),
  "changes-ask-abort": changes("conflict", "Abort merge…"),
  "changes-not-done": changes("silent-not-done", "Push…", "Push"),
  "changes-offline": { at: review, arrange: goAway },
  worktree: { at: details, arrange: show("ready") },
  "worktree-none": { at: details, arrange: show("no-worktree") },
  "worktree-create": { at: details, arrange: show("no-worktree"), press: ["Create worktree…"] },
  "worktree-untrusted": {
    at: details, arrange: show("untrusted-worktree"), press: ["Create worktree…", "Trust and create"],
  },
  "worktree-discard": { at: details, arrange: show("uncommitted"), press: ["Discard…"] },
} satisfies Record<string, DemoScenario>;
