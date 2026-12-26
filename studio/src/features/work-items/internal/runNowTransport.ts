import type { ChosenRunHost } from "../../agents/terminal";
import { studioRuntime } from "../../../runtime";
import { FoundationGraphQlError } from "../../../shared/apollo/errorLink";
import {
  RunWorkTrackerWorkItemNowDocument,
  type RunNowPayload,
} from "./runNowOperation";

export interface RunNowResponse {
  target_id: string;
  committed_state: { id: string; name: string };
  committed_issue_type: { id: string; name: string };
  run: { target_id: string; agent: string; agent_run_id: string };
}

export interface RunNowRefusal {
  target_id: string;
  committed_state: { id: string; name: string } | null;
  committed_issue_type: { id: string; name: string } | null;
  run: null;
  detail: string;
  code: string;
  remedy?: string | null;
}

export class RunNowRefusalError extends Error {
  readonly body: RunNowRefusal;

  constructor(body: RunNowRefusal) {
    super(body.detail);
    this.name = "RunNowRefusalError";
    this.body = body;
  }
}

function refusal(payload: RunNowPayload): RunNowRefusalError {
  const body: RunNowRefusal = {
    target_id: payload.target_id,
    committed_state: payload.committed_state,
    committed_issue_type: payload.committed_issue_type,
    run: null,
    detail: payload.detail,
    code: payload.code,
    remedy: payload.remedy,
  };
  return new RunNowRefusalError(body);
}

/**
 * `host` is a person's choice ("Run in terminal", or the host menu) and is
 * sent only then: absent, Rust resolves the stored default (D-9).
 * `requestIdentity` is a caller's own, so its retry cannot act twice.
 */
export function runWorkItemNow(
  issueId: string,
  host?: ChosenRunHost,
  chatEnvironmentId?: string,
  requestIdentity: string = crypto.randomUUID(),
): Promise<RunNowResponse> {
  return studioRuntime().writeWorkTracker({
    graphQl: async (execute) => {
      const variables = {
        idOrKey: issueId,
        requestIdentity,
        ...(host ? { host } : {}),
        ...(chatEnvironmentId ? { chatEnvironmentId } : {}),
      };
      let response;
      try {
        response = await execute(RunWorkTrackerWorkItemNowDocument, variables);
      } catch (error) {
        if (error instanceof FoundationGraphQlError) throw error;
        response = await execute(RunWorkTrackerWorkItemNowDocument, variables);
      }
      const payload = response.run_now;
      if (!payload.run || !payload.committed_state || !payload.committed_issue_type) {
        throw refusal(payload);
      }
      return {
        target_id: payload.target_id,
        committed_state: payload.committed_state,
        committed_issue_type: payload.committed_issue_type,
        run: payload.run,
      };
    },
  });
}
