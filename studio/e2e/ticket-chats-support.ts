import { expect, type Locator, type Page } from "@playwright/test";
import { getWorkflowCatalog, graphql, openWorkItem } from "./support";
import { movedWorkflowRun } from "./board-folder-support";
import { selectState } from "./work-items-migration-support";
import { WorkTrackerWorkItemDocument } from "../src/features/work-items/generated/workItems.documents";
import { CreateWorkTrackerTransitionDocument } from "../src/features/workflows/generated/workflows.documents";

const first = "20000000000040008000000000000001";
const second = "20000000000040008000000000000002";
const started = "2026-12-08T09:00:00Z";
const endedAt = "2026-12-08T10:00:00Z";

interface TicketChatsFixture {
  projectId: string;
  moduleId: string;
  moduleName: string;
  taskId: string;
  taskName: string;
  closeTicket?: boolean;
  remoteWorkflow?: boolean;
  exerciseMove?(workflow: Locator, added: Locator, publishMove: () => Promise<void>): Promise<void>;
  /** The fake peer's version; the mocked host re-checks it on its own. */
  remoteCompatibility?: {
    opened: string[];
    externalAvailable(): Promise<void>;
    compatible(): Promise<void>;
    selects(): Promise<number>;
  };
  /** The owning Mac is unreachable until `reachable()`; Retry selects again. */
  remoteUnreachable?: {
    reachable(): Promise<void>;
    selects(): Promise<number>;
  };
}

/** Supplies task chat status over the real browser's GraphQL subscription boundary. */
export async function exerciseMultipleTicketChats(page: Page, fixture: TicketChatsFixture) {
  const ended = new Set<string>();
  let publishedMove = false;
  let closedStateId: string | undefined;
  if (fixture.closeTicket) {
    const catalogue = await getWorkflowCatalog(page.request, fixture.projectId);
    const item = (await graphql(page.request, WorkTrackerWorkItemDocument, { id: fixture.taskId })).work_item.nodes[0]!;
    const kind = catalogue.issue_types.nodes.find((row) => row.id === item.issue_type_id)!;
    const closed = catalogue.states.nodes.find((row) => row.name === "Done" && row.group === "completed")!;
    expect(closed, "the closed-state browser fixture").toBeTruthy();
    closedStateId = closed.id;
    if (!kind.transitions.nodes.some((edge) => edge.from_state === item.state_id && edge.to_state === closed.id)) {
      await graphql(page.request, CreateWorkTrackerTransitionDocument, {
        issueTypeId: kind.id, fromStateId: item.state_id!, toStateId: closed.id,
        agentAllowed: true, handoff: false, workflowRevision: kind.workflow_revision,
      });
    }
  }
  const remoteRun = `board:mini:${first}`;
  function run(id: string) {
    const workflow = id === first || id === movedWorkflowRun;
    const remote = id === first && fixture.remoteWorkflow;
    const state = remote && publishedMove ? "exited" : workflow ? "working" : "needs_input";
    return {
      __typename: "AgentRunHolding",
      agent_run_id: remote ? remoteRun : id,
      project_id: fixture.projectId,
      task_id: fixture.taskId,
      module_id: fixture.moduleId,
      agent: "codex",
      scope: "task",
      launch_state: "Ideas",
      launch_model: null,
      stage_skill_availability: null,
      started_at: started,
      state,
      effective_state: state,
      attention_reason: null,
      updated_at: started,
      provider_session_id: null,
      output_sequence: 0,
      last_output_at: null,
      host: "t3_thread",
      workflow_chat: workflow,
      outside_activity_at: null,
      closed_at: null,
      board_location: remote ? {
        __typename: "BoardRunLocation",
        mac_id: "mini", mac_name: "Mini", person_id: "mina", person_name: "Mina",
        source_run_id: first, remote: true, last_known: !fixture.remoteCompatibility,
        t3_environment_id: "mini-environment", t3_thread_id: "mini-thread",
      } : null,
    };
  }
  const live = () => (publishedMove ? [first, second, movedWorkflowRun] : [first, second]).filter((id) => !ended.has(id)).map(run);
  await page.route("**/graphql/subscribe", async (route) => {
    const { request } = route.request().postDataJSON();
    if (JSON.parse(request).operationName !== "RunStatusStream") return route.fallback();
    const frame = {
      type: "next",
      payload: { data: { run_status_stream: {
        __typename: "RunStatusSnapshot",
        project_id: fixture.projectId,
        cursor: ended.size + (publishedMove ? 2 : 1),
        at: started,
        runs: live(),
        automation_attempts: [],
      } } },
    };
    await route.fulfill({ contentType: "text/event-stream", body: `data: ${JSON.stringify(frame)}\n\n` });
  });
  await page.route("**/graphql", async (route) => {
    const body = route.request().postDataJSON();
    if (body?.operationName === "LiveRunStatusPreload" && body.variables.projectId === fixture.projectId) {
      return route.fulfill({ json: { data: { agent_run_holdings: live(), automation_attempts: [] } } });
    }
    if (body?.operationName === "EndChatConversation") {
      const id = body.variables.id;
      ended.add(id);
      return route.fulfill({ json: { data: {
        update_agent_run: { __typename: "AgentRuns", id, status: "terminated", endedAt },
      } } });
    }
    if (body?.operationName === "TransitionWorkTrackerWorkItem" && closedStateId
      && body.variables.id?.replaceAll("-", "") === fixture.taskId.replaceAll("-", "")) {
      const response = await route.fetch();
      const envelope = await response.json();
      if (envelope.data?.update_work_item?.state_id?.replaceAll("-", "") === closedStateId.replaceAll("-", "")) {
        // Rust commits the actual state move. The missing chat host's end
        // outcomes are supplied at the same network boundary as its runs;
        // backend integration separately proves that a close emits them.
        ended.add(first);
        ended.add(second);
      }
      return route.fulfill({ response, json: envelope });
    }
    if (body?.operationName === "WorkItemEndedRuns" && body.variables.issueId?.replaceAll("-", "") === fixture.taskId.replaceAll("-", "")) {
      const response = await route.fetch();
      const envelope = await response.json();
      const [item] = envelope.data.work_item.nodes;
      item.ended_runs.nodes.push(...Array.from(ended, (id) => ({
        __typename: "AgentRuns",
        agent_run_id: id,
        agent: "codex",
        scope: "task",
        status: "terminated",
        host: "t3_thread",
        workflow_chat: id === first,
        closed_at: null,
        started_at: started,
        ended_at: endedAt,
        exit_code: null,
        launch_state: "Ideas",
        launch_model: null,
        stage_skill_availability: null,
        provider_session_id: null,
        terminal_session: { __typename: "AgentTerminalSessionsConnection", nodes: [] },
      })));
      return route.fulfill({ response, json: envelope });
    }
    return route.fallback();
  });

  await page.goto("/?agent-chat=1");
  const module = page.getByRole("tab", { name: fixture.moduleName, exact: true });
  const openTicket = async () => {
    await module.click();
    await openWorkItem(page, fixture.taskName);
  };
  await openTicket();

  const remoteSuffix = fixture.remoteWorkflow
    ? ` · Mina on Mini${fixture.remoteCompatibility ? "" : " · Last known"}`
    : "";
  const workflow = page.getByRole("tab", { name: `Chat 00000001 · Workflow for ${fixture.taskName}${remoteSuffix}` });
  const added = page.getByRole("tab", { name: `Chat 00000002 for ${fixture.taskName}` });
  const summary = page.getByTestId("task-chat-summary");
  await expect(workflow).toBeVisible();
  await expect(added).toBeVisible();
  if (fixture.exerciseMove) {
    await fixture.exerciseMove(workflow, added, async () => {
      publishedMove = true;
      await page.evaluate(() => window.dispatchEvent(new Event("online")));
    });
    return;
  }
  if (fixture.remoteCompatibility) {
    await workflow.click();
    const view = page.getByTestId("agent-chat-state");
    await expect(view).toHaveAttribute("data-state", "remote-version-mismatch-no-external");
    await expect(page.getByRole("button", { name: "Open in T3 Code" })).toHaveCount(0);
    await fixture.remoteCompatibility.externalAvailable();
    await expect(view).toHaveAttribute("data-state", "remote-version-mismatch");
    await expect(view).toContainText("T3 Code on Mini");
    await expect(page.getByTestId("agent-chat-skeleton")).toHaveCount(0);
    await page.getByRole("button", { name: "Open in T3 Code" }).press("Enter");
    await expect.poll(() => fixture.remoteCompatibility?.opened).toEqual([remoteRun]);
    // The host recovers the selected tab by itself: the page selects only once.
    await fixture.remoteCompatibility.compatible();
    await expect(view).toHaveCount(0);
    await expect(workflow).toHaveAttribute("aria-selected", "true");
    expect(await fixture.remoteCompatibility.selects()).toBe(1);
    return;
  }
  if (fixture.remoteUnreachable) {
    await workflow.click();
    const view = page.getByTestId("agent-chat-state");
    await expect(view).toHaveAttribute("data-state", "host-unreachable");
    await expect(view).toHaveText("Ticketry can’t reach Mini. The chat may still be running there.");
    await expect(view).not.toContainText("Chat host");
    // The tab keeps its owner and Last known badge while the Mac is away.
    await expect(workflow).toHaveAttribute("aria-selected", "true");
    const retry = page.getByRole("button", { name: "Retry", exact: true });
    await retry.click();
    await expect(view).toHaveAttribute("data-state", "host-unreachable");
    await expect.poll(() => fixture.remoteUnreachable!.selects()).toBe(2);
    await fixture.remoteUnreachable.reachable();
    await retry.press("Enter");
    await expect.poll(() => fixture.remoteUnreachable!.selects()).toBe(3);
    await expect(view).toHaveCount(0);
    await expect(workflow).toHaveAttribute("aria-selected", "true");
    return;
  }
  if (fixture.remoteWorkflow) {
    await expect(summary).toHaveText("2 chats · Mina on Mini · Last known · Chat 00000002 needs attention");
    await workflow.click();
    await expect(page.getByText("Last known status")).toBeVisible();
    await expect(page.getByRole("button", { name: /^End chat: Chat 00000001/ })).toHaveCount(0);
    await expect(page.getByRole("button", { name: /^Close chat 00000001/ })).toHaveCount(0);
    await page.reload();
    await module.click();
    await expect(summary).toHaveText("2 chats · Mina on Mini · Last known · Chat 00000002 needs attention");
    await openWorkItem(page, fixture.taskName);
    await expect(workflow).toBeVisible();
    await expect(added).toBeVisible();
    await workflow.click();
    await expect(page.getByText("Last known status")).toBeVisible();
    expect([...ended]).toEqual([]);
    return;
  }
  await expect(summary).toHaveText("2 chats · Chat 00000002 needs attention");

  await workflow.click();
  await page.getByRole("button", { name: /^End chat: Chat 00000001/ }).click();
  await page.getByRole("button", { name: "Keep", exact: true }).click();
  expect([...ended]).toEqual([]);
  await page.getByRole("button", { name: /^End chat: Chat 00000001/ }).click();
  await page.getByRole("button", { name: "End chat", exact: true }).click();
  await expect.poll(() => [...ended]).toEqual([first]);
  await expect(workflow).toHaveAttribute("title", /\(ended\)/);
  await expect(added).not.toHaveAttribute("title", /\(ended\)/);
  await expect(summary).toHaveCount(0);

  await page.reload();
  await openTicket();
  await expect(workflow).toHaveAttribute("title", /\(ended\)/);
  await expect(added).toBeVisible();
  await expect(added).not.toHaveAttribute("title", /\(ended\)/);
  if (fixture.closeTicket) {
    await page.getByRole("tab", { name: "Details", exact: true }).click();
    await selectState(page, "Done");
    await expect.poll(() => [...ended]).toEqual([first, second]);
    await page.reload();
    await openTicket();
    await expect(workflow).toHaveAttribute("title", /\(ended\)/);
    await expect(added).toHaveAttribute("title", /\(ended\)/);
    await expect(summary).toHaveCount(0);
  }
}
