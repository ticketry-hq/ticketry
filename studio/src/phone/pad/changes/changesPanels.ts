import type { GitRequest } from "../data/changes/gitAction";
import type { AskedAbout } from "./gitQuestions";

/** The sheets of this part. Each has `part: "changes"` and a `name`. */
export type ChangesPanel = { readonly part: "changes" } & (
  /** Asks before `request` is sent. */
  | { readonly name: "ask"; readonly request: GitRequest; readonly about: AskedAbout }
  /** Asks before a worktree is deleted, once the Mac has said what goes with it. */
  | { readonly name: "discard"; readonly moduleId: string; readonly ticketId: string }
  | { readonly name: "merge"; readonly moduleId: string; readonly ticketId: string }
  /** Another checkout of the module; `ticketId` is the one on screen. */
  | { readonly name: "checkouts"; readonly moduleId: string; readonly ticketId: string | null }
);
