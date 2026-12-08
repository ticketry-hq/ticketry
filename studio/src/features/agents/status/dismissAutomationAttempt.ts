/**
 * Studio's Automation Attempt dismissal writer: settles a failed lineage a
 * person has dealt with another way (the chicklet's 'Run in terminal'), so its
 * Retry can no longer start a second agent over the one they chose.
 *
 * It uses the same in-process transport as retryAutomationAttempt. The
 * projection carries no dismissal field, so the lineage is dropped from the
 * holding here, and the stream's `automation_attempt_dismissed` fact does the
 * same for every other window.
 */
import { executeGraphQlTransport } from "../../../runtime/graphQlTransport";
import { studioRuntime } from "../../../runtime";
import { graphQlMutationError } from "../../../shared/api/graphqlError";
import { DismissAutomationAttemptDocument } from "./generated/attempts.documents";
import { dropAutomationAttempt } from "./apolloHolding";

export async function dismissAutomationAttempt(attemptId: string): Promise<void> {
  const transport = studioRuntime().statusStream();
  if (transport === null) {
    throw new Error(
      "Automation Attempt dismissal requires the desktop status transport.",
    );
  }
  const data = await executeGraphQlTransport(
    DismissAutomationAttemptDocument,
    { attemptId },
    transport,
  ).catch((error: unknown) => graphQlMutationError(error));
  dropAutomationAttempt(data.dismiss_automation_attempt.root_attempt_id);
}
