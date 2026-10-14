import { readFile, realpath } from "node:fs/promises";
import { join } from "node:path";
import { expect, type APIRequestContext } from "@playwright/test";
import { CreateTerminalSessionDocument, TaskTerminalSessionsDocument } from "../src/features/agents/terminal/generated/terminalSessions.documents";
import { agentStatus, prepareAgentProvider, terminateAgent, waitForAgentExit } from "./agent-lifecycle-support";
import { fixtureConversation, releaseConversation } from "./conversation-support";
import { configureCodexDefault, createWorkItem, getWorkflowCatalog, graphql } from "./support";
import type { managerFixture } from "./module-manager-support";

type ManagerFixture = Awaited<ReturnType<typeof managerFixture>>;
type OwnedRun = { runId: string; taskId: string };
type LiveRun = OwnedRun & { providerSessionId: string; pid: number };

/** Launch real disposable providers; the browser's production status stream stays untouched. */
export async function launchManagerAgents(request: APIRequestContext, fixture: ManagerFixture, count: number) {
  const owned: OwnedRun[] = [];
  const tasks: string[] = [];
  const runs: LiveRun[] = [];
  const providerRoot = process.env.TICKETRY_E2E_PROVIDER_DIR;
  if (!providerRoot) throw new Error("Module Manager live fixtures require the isolated Playwright provider");

  async function cleanup() {
    // Recover an acknowledged server write whose HTTP response or subsequent readiness check failed.
    const recovered = await Promise.allSettled(tasks.map(async (taskId) => {
      const rows = (await graphql(request, TaskTerminalSessionsDocument, { taskId, limit: 100 })).terminal_sessions.sessions;
      for (const row of rows) {
        if (!owned.some(run => run.runId === row.agent_run_id)) owned.push({ runId: row.agent_run_id, taskId });
      }
    }));
    const stopped = await Promise.allSettled(owned.map(async ({ runId, taskId }) => {
      // Attempt production termination even if writing a provider release signal fails.
      const signals = await Promise.allSettled([releaseConversation(runId), terminateAgent(request, runId)]);
      await waitForAgentExit(request, taskId, runId);
      const failures = signals.filter((result): result is PromiseRejectedResult => result.status === "rejected");
      if (failures.length) throw new AggregateError(failures.map(result => result.reason), `Fixture ${runId} cleanup signals failed`);
    }));
    const failures = [...recovered, ...stopped].filter((result): result is PromiseRejectedResult => result.status === "rejected");
    if (failures.length) throw new AggregateError(failures.map(result => result.reason), "Module Manager fixture cleanup failed");
    await expect.poll(async () => (await agentStatus(request, fixture.project.id)).agent_run_holdings
      .filter(run => run.task_id != null && tasks.includes(run.task_id))).toEqual([]);
  }

  async function assertLive() {
    await expect(async () => {
      const holdings = (await agentStatus(request, fixture.project.id)).agent_run_holdings
        .filter(run => run.module_id === fixture.first.id);
      expect(holdings).toHaveLength(count);
      for (const run of runs) {
        expect(holdings.find(row => row.agent_run_id === run.runId)).toMatchObject({
          project_id: fixture.project.id, module_id: fixture.first.id, task_id: run.taskId,
          agent: "codex", scope: "task", state: "working", effective_state: "working",
          provider_session_id: run.providerSessionId,
        });
        const terminals = (await graphql(request, TaskTerminalSessionsDocument, { taskId: run.taskId, limit: 100 })).terminal_sessions.sessions;
        // AgentTerminalSessions is keyed by agent_run_id: this is the persisted terminal identity.
        expect(terminals).toHaveLength(1);
        expect(terminals[0]).toMatchObject({ agent_run_id: run.runId, module_id: fixture.first.id,
          scope: "task", agent_run: { id: run.runId, agent: "codex" } });
        const marker = await fixtureConversation(run.runId);
        expect(marker).toMatchObject({ runId: run.runId, sessionId: run.providerSessionId, pid: run.pid });
        expect(() => process.kill(run.pid, 0)).not.toThrow();
      }
    }).toPass({ timeout: 20_000 });
  }

  try {
    await configureCodexDefault(request);
    await prepareAgentProvider();
    const catalog = await getWorkflowCatalog(request, fixture.project.id);
    const storyType = catalog.issue_types.nodes.find(type => type.name === "Story")!;
    for (let index = 0; index < count; index++) {
      const task = await createWorkItem(request, fixture.project.id, {
        name: `${fixture.prefix} Overflow ${index + 1}`, parent_id: fixture.first.id, issue_type_id: storyType.id,
      });
      tasks.push(task.id);
      const { terminal_session: terminal } = await graphql(request, CreateTerminalSessionDocument, {
        clientRequestId: crypto.randomUUID(), projectId: fixture.project.id, issueId: task.id,
        moduleId: fixture.first.id, targetId: task.id, kind: "task", provider: "codex",
        workingDirectoryIdentity: `task:${task.id.replace(/-/g, "")}`, columns: 80, rows: 24,
      });
      owned.push({ runId: terminal.agent_run_id, taskId: task.id });
      await expect.poll(() => fixtureConversation(terminal.agent_run_id), { timeout: 15_000 }).not.toBeNull();
      const marker = JSON.parse(await readFile(join(providerRoot, `${terminal.agent_run_id}.interactive.json`), "utf8")) as {
        runId: string; sessionId: string; pid: number; cwd: string; args: string[];
      };
      expect(marker.runId).toBe(terminal.agent_run_id);
      expect(await realpath(marker.cwd)).toBe(await realpath(fixture.folder));
      const bridgeConfig = marker.args.find(argument => argument.startsWith("mcp_servers=")) ?? "";
      const bridgeArgsJson = bridgeConfig.match(/args=(\[.*?\]),command=/)?.[1];
      expect(bridgeArgsJson, "the production run-scoped MCP launch arguments").toBeTruthy();
      const bridgeArgs = JSON.parse(bridgeArgsJson!) as string[];
      expect(bridgeArgs[bridgeArgs.indexOf("--agent-run-id") + 1]).toBe(terminal.agent_run_id);
      runs.push({ runId: terminal.agent_run_id, taskId: task.id, providerSessionId: marker.sessionId, pid: marker.pid });
      const hooks = await readFile(join(providerRoot, `${terminal.agent_run_id}.hooks.log`), "utf8");
      expect(hooks).toContain("SessionStart");
      expect(hooks).toContain("UserPromptSubmit");
    }
    await assertLive();
    return { runs, assertLive, cleanup };
  } catch (error) {
    try { await cleanup(); } catch (cleanupError) {
      throw new AggregateError([error, cleanupError], "Module Manager live fixture setup and cleanup failed");
    }
    throw error;
  }
}
