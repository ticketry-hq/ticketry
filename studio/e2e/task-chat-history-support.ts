import type { Page } from "@playwright/test";
import type { TaskChatHistoryFieldsFragment } from "../src/features/agents/terminal/generated/taskChatRuns.documents";

type FixtureChat = TaskChatHistoryFieldsFragment & { __typename: "AgentRuns" };

export function taskChatHistoryRow(
  id: string,
  title: string,
  overrides: Partial<TaskChatHistoryFieldsFragment> = {},
): FixtureChat {
  return {
    __typename: "AgentRuns",
    id,
    agent: "codex",
    status: "terminated",
    startedAt: "2026-12-08T09:00:00Z",
    endedAt: "2026-12-08T09:05:00Z",
    conversationTitle: title,
    t3ThreadId: `thread-${id}`,
    outsideActivityAt: null,
    closedAt: null,
    closedBy: null,
    reopenedAt: null,
    ...overrides,
  };
}

/** Browser development has no T3 sidecar. Only this ticket's responses are replaced. */
export async function mockTaskChatHistory(
  page: Page,
  taskId: string,
  initial: FixtureChat[],
  activityOnClose: string | null = null,
) {
  const reopened: string[] = [];
  const closed: string[] = [];
  const acknowledged: string[] = [];
  const rows = new Map(initial.map((row) => [row.id, row]));
  await page.route("**/graphql", async (route) => {
    const body = route.request().postDataJSON();
    if (
      body?.operationName === "TaskChatRuns" &&
      body.variables?.issueId?.replace(/-/g, "") === taskId.replace(/-/g, "")
    ) {
      const all = [...rows.values()];
      await route.fulfill({ json: { data: {
        ended: { __typename: "AgentRunsConnection", nodes: all.filter((row) => !row.closedAt && !row.reopenedAt) },
        reopened: { __typename: "AgentRunsConnection", nodes: all.filter((row) => !row.closedAt && row.reopenedAt) },
        closed: { __typename: "AgentRunsConnection", nodes: all.filter((row) => row.closedAt && row.t3ThreadId) },
        latest: { __typename: "AgentRunsConnection", nodes: all.sort((a, b) => b.startedAt.localeCompare(a.startedAt)).slice(0, 1) },
      } } });
      return;
    }
    const row = rows.get(body?.variables?.id);
    if (row && body?.operationName === "CloseChatConversation") {
      closed.push(row.id);
      const updated = {
        ...row, closedAt: "2026-12-09T09:55:00Z", closedBy: "person",
        outsideActivityAt: activityOnClose ?? row.outsideActivityAt,
      };
      rows.set(row.id, updated);
      await route.fulfill({ json: { data: {
        update_agent_run: {
          __typename: "AgentRuns", id: updated.id, status: updated.status, endedAt: updated.endedAt,
          closedAt: updated.closedAt,
        },
      } } });
      return;
    }
    if (row && body?.operationName === "ReopenChatConversation") {
      reopened.push(row.id);
      rows.set(row.id, {
        ...row, closedAt: null, closedBy: null, reopenedAt: "2026-12-09T10:00:00Z",
      });
      const updated = rows.get(row.id)!;
      await route.fulfill({ json: { data: {
        update_agent_run: {
          __typename: "AgentRuns", id: updated.id, status: updated.status, endedAt: updated.endedAt,
          closedAt: updated.closedAt, closedBy: updated.closedBy, reopenedAt: updated.reopenedAt,
        },
      } } });
      return;
    }
    if (row && body?.operationName === "AcknowledgeChatOutsideActivity") {
      acknowledged.push(row.id);
      rows.set(row.id, { ...row, outsideActivityAt: null });
      await route.fulfill({ json: { data: {
        update_agent_run: { __typename: "AgentRuns", id: row.id, status: row.status },
      } } });
      return;
    }
    await route.fallback();
  });
  return { closed, reopened, acknowledged };
}

/** Supply a live ticket run through the browser's real status-frame consumer. */
export async function mockLiveTaskChat(page: Page, taskId: string, moduleId: string) {
  const at = "2026-12-09T09:45:00Z";
  const run = {
    __typename: "AgentRunHolding",
    agent_run_id: "live-ticket-chat",
    task_id: taskId, module_id: moduleId,
    host: "t3_thread", agent: "codex", scope: "task",
    state: "working", effective_state: "working",
    launch_state: null, launch_model: null, stage_skill_availability: null,
    provider_session_id: null, attention_reason: null,
    started_at: at, updated_at: at, output_sequence: 0, last_output_at: null,
    outside_activity_at: null, closed_at: null, reopened_at: null,
  };
  await page.route("**/graphql", async (route) => {
    const request = route.request().postDataJSON();
    if (request?.operationName !== "LiveRunStatusPreload") return route.fallback();
    const response = await route.fetch();
    const envelope = await response.json();
    envelope.data.agent_run_holdings.push({ ...run, project_id: request.variables.projectId });
    await route.fulfill({ response, json: envelope });
  });
  await page.addInitScript(({ run, at }) => {
    const fetchUnmocked = window.fetch.bind(window);
    window.fetch = async (input, init) => {
      const url = typeof input === "string" ? input : input instanceof URL ? input.href : input.url;
      if (!url.endsWith("/graphql/subscribe") || typeof init?.body !== "string") return fetchUnmocked(input, init);
      const { request } = JSON.parse(init.body) as { request: string };
      const parsed = JSON.parse(request) as { operationName: string; variables: { projectId: string } };
      if (parsed.operationName !== "RunStatusStream") return fetchUnmocked(input, init);
      const projectId = parsed.variables.projectId;
      const encoder = new TextEncoder();
      const stream = new ReadableStream<Uint8Array>({
        start(controller) {
          function emit(frame: unknown) {
            controller.enqueue(encoder.encode(`data: ${JSON.stringify({
              type: "next", payload: { data: { run_status_stream: frame } },
            })}\n\n`));
          }
          emit({
            __typename: "RunStatusSnapshot", project_id: projectId, cursor: 1, at,
            runs: [{ ...run, project_id: projectId }],
            automation_attempts: [],
          });
          emit({ __typename: "RunStatusCaughtUp", project_id: projectId, cursor: 1 });
          init.signal?.addEventListener("abort", () => controller.close(), { once: true });
        },
      });
      return new Response(stream, { headers: { "Content-Type": "text/event-stream" } });
    };
  }, { run, at });
}
