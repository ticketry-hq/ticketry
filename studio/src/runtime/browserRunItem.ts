import { ApiError } from "../shared/api/errors";
import type { BrowserRunItemRuntime } from "./contract";

const RUNTIME_CONFIGURATION_PATH = "/runtime-configuration";
const RUN_ITEM_PATH = "/run-item";

function adapterRoute(graphQlApi: string, path: string): string {
  return `${graphQlApi.replace(/\/graphql\/?$/, "")}${path}`;
}

/** The adapter's answer, or null when it could not be read. */
async function readChatHostInstalled(url: string): Promise<boolean | null> {
  try {
    const response = await fetch(url, { cache: "no-store" });
    if (!response.ok) return null;
    const body = (await response.json()) as { chatHost?: unknown };
    return body.chatHost === true;
  } catch (error) {
    console.warn("[run-item] adapter runtime configuration unavailable", error);
    return null;
  }
}

/**
 * Browser development's Run item through the Rust adapter. The adapter
 * installs its chat host before it listens, so one answer per page holds;
 * a failed read counts as no chat host and is not kept, so the next Run asks
 * again.
 */
export function browserRunItem(graphQlApi: string): BrowserRunItemRuntime {
  const configurationUrl = adapterRoute(graphQlApi, RUNTIME_CONFIGURATION_PATH);
  const runItemUrl = adapterRoute(graphQlApi, RUN_ITEM_PATH);
  let installed: Promise<boolean> | null = null;
  return Object.freeze({
    chatHostInstalled: () => {
      installed ??= readChatHostInstalled(configurationUrl).then((answer) => {
        if (answer === null) installed = null;
        return answer === true;
      });
      return installed;
    },
    launch: async (issueId: string, host?: string) => {
      const response = await fetch(runItemUrl, {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify(host ? { issueId, host } : { issueId }),
      });
      const body = (await response.json().catch(() => null)) as
        | { agent_run_id?: unknown; delivery?: unknown; code?: unknown }
        | null;
      if (!response.ok || typeof body?.agent_run_id !== "string") {
        const code = typeof body?.code === "string" ? body.code : "terminal_launch_unavailable";
        // The same shape a refused GraphQL launch throws, so the refusal
        // copy and its 'Run in terminal' read the code unchanged.
        throw new ApiError(response.status, code, { code, detail: code });
      }
      return typeof body.delivery === "string"
        ? { agent_run_id: body.agent_run_id, delivery: body.delivery }
        : { agent_run_id: body.agent_run_id };
    },
  });
}
