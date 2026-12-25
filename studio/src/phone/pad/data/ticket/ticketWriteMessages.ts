import {
  failureMessage,
  graphQlCode,
} from "../../../data/actions/refusalMessages";
import { phoneLinkFailure } from "../../../link/phoneLinkFailure";

const GONE = "It is no longer on your Mac.";
const NOT_VALID = "Your Mac did not accept this. Change it and try again.";
const LOOP = "That would make the two wait for each other, so neither could go on.";

/** What the Mac refuses about a ticket's own fields, beside what the phone app knows. */
const EDITING: Readonly<Record<string, string>> = {
  blocker_cycle: LOOP,
  self_blocker: "A ticket cannot wait for itself.",
  duplicate_blocker: "It waits for that ticket already.",
  field_validation: NOT_VALID,
  validation: NOT_VALID,
  foreign_scope: "That belongs to another project.",
  not_found: GONE,
};

const PARENT: Readonly<Record<string, string>> = {
  ...EDITING,
  field_validation: "It cannot go there. Pick another place.",
  validation: "It cannot go there. Pick another place.",
};

const DELETING: Readonly<Record<string, string>> = {
  ...EDITING,
  conflict: "It has sub-tickets, maybe archived ones. Delete or move those first.",
};

const RESUMING: Readonly<Record<string, string>> = {
  cwd_missing: "The folder it worked in is gone, so it cannot go on. Start a new one.",
  run_still_active: "This agent is still running.",
  resume_unsupported: "This agent cannot go on. Start a new one.",
  terminal_session_not_found: "Your Mac no longer has this session. Start a new one.",
  launch_model_unavailable: "The model it ran with is not on your Mac now. Start a new one.",
};

const from = (sentences: Readonly<Record<string, string>>) => (error: unknown): string => {
  const code = graphQlCode(error);
  const own = typeof code === "string" ? sentences[code] : undefined;
  return !phoneLinkFailure(error) && own ? own : failureMessage(error);
};

export const editMessage = from(EDITING);
export const parentMessage = from(PARENT);
export const deleteMessage = from(DELETING);
export const resumeMessage = from(RESUMING);
