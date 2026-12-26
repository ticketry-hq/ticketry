import { describe, expect, it } from "vitest";
import { readFileSync, readdirSync, statSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";

const SRC = resolve(__dirname, "../..");
const PRODUCT_ROOTS = [
  "features/agents",
  "features/studio",
  "features/projects",
  "features/sprints",
  "features/planning-graph",
  "features/settings",
  "features/work-items",
  "features/workflows",
  "features/terminal-panel",
] as const;

// Deliberately small product interfaces. Heavy UI files are also explicit
// entrypoints because React.lazy() must name a literal, statically analyzable
// module instead of pulling a broad barrel into the initial chunk.
const PUBLIC_ENTRYPOINTS = new Set([
  "features/agent-start",
  "features/agents/api/agentApi",
  "features/agents/actions/agentRunActions",
  "features/agents/launch-refusal",
  "features/agents/lifecycle",
  "features/agents/run-host",
  "features/agents/status",
  "features/agents/status/launchDiscoveryTrace",
  // The run cache reads, without the status barrel's React hooks and
  // components: the desktop runtime and the chat Move conflict need only these.
  "features/agents/status/apolloHolding",
  "features/agents/status/stream/liveRunPreload",
  "features/agents/status/stream/statusStreamFeed",
  "features/agents/terminal",
  "features/agents/terminal/appNavigation",
  "features/agents/terminal/create/launchTerminalCreate",
  "features/agents/terminal/create/types",
  "features/agents/terminal/AgentPicker",
  "features/agents/terminal/ModuleFolder",
  "features/agents/terminal/ModuleFolderSelection",
  "features/agents/terminal/PromptInput",
  "features/agents/terminal/instantRunTickets",
  "features/agents/types",
  "features/agents/worktrees",
  "features/agents/worktrees/t3-adoption",
  "features/agents/worktrees/worktreeTrustDeferrals",
  "features/studio/lib/liveTerminalCycle",
  "features/studio/lib/moduleFolderPath",
  "features/studio/lib/defaultProject",
  "features/work-items",
  "features/studio/lib/types",
  "features/studio/modals/AddModule",
  "features/studio/modals/AddProject",
  "features/studio/modals/KeyboardShortcutsModal",
  "features/studio/modals/ParentUpdate",
  "features/studio/modals/PlanFeature",
  "features/studio/modals/SettingsModal",
  "features/studio/modals/StatusUpdate",
  "state/clientStore",
  "features/projects",
  // The project read, without the projects barrel: the workflow catalog is
  // shared with the phone page, which must not load the desktop's screens.
  "features/projects/generated/projects.documents",
  "features/projects/queries/readTransport",
  "features/sprints",
  "features/sprints/index",
  "features/planning-graph",
  "features/planning-graph/index",
  "features/settings",
  "features/settings/changeLedger",
  "features/settings/generated/providerCatalog.documents",
  // The resume-point controller runs headless, without the Settings UI barrel.
  "features/settings/generated/resumePoint.documents",
  "features/settings/store",
  // The cached default-host read, without the Settings UI barrel (S5).
  "features/settings/instant/instantLaunchSettingQuery",
  "features/work-items",
  "features/workflows",
  "features/work-items/queries",
  "features/workflows/ModelConfigurationPanel",
  "features/workflows/providerQueries",
  "features/workflows/queries/projectCatalog",
  "features/workflows/LaunchDefaultPicker",
  "features/workflows/launchBindingValidation",
  "features/workflows/launchProviderCatalog",
  "features/workflows/StateConfigurationPanel",
  "features/workflows/WorkflowSettingsPanel",
  "features/workflows/workflowEditorStore",
  "features/terminal-panel",
  // The panel's furniture (open state, height, shell focus) is what the edit
  // view's zone cycle needs; the panel's UI is deliberately not on that path.
  "features/terminal-panel/panelStore",
]);

// What the phone page shares with the desktop beyond those: leaf modules only.
// A barrel would bring the desktop's screens along, which
// `phone/importGraph.test.ts` refuses.
const PHONE_ENTRYPOINTS = new Set([
  "features/agent-start/modelNames",
  "features/agents/status/holdingRunHost",
  "features/agents/status/hooks",
  "features/agents/status/runPresentation",
  "features/agents/status/runScopes",
  "features/agents/status/statusStreamClient",
  "features/agents/status/statusStreamCursors",
  "features/agents/status/stream/authoritativeReset",
  "features/agents/status/stream/runFactHolding",
  "features/agents/status/stream/statusFacts",
  "features/agents/status/stream/statusHoldingAdapters",
  "features/agents/status/types",
  "features/agents/terminal/generated/acknowledgeOutsideActivity.documents",
  "features/agents/terminal/generated/agentRunCreate.documents",
  "features/agents/terminal/generated/closeChatConversation.documents",
  "features/agents/terminal/generated/endChatConversation.documents",
  "features/agents/terminal/generated/instantRunTicketTitle.documents",
  "features/agents/terminal/generated/terminalSessions.documents",
  "features/agents/terminal/generated/updateInstantConversationTitle.documents",
  "features/agents/terminal/generated/workItemRunRestoration.documents",
  "features/agents/worktrees/changes/FileDiffSurface",
  "features/agents/worktrees/changes/PullRequestStatus",
  "features/agents/worktrees/changes/RawPatch",
  "features/agents/worktrees/changes/changedFileBadge",
  "features/agents/worktrees/changes/changedFileTree",
  "features/agents/worktrees/changes/mergeConflictPrompt",
  "features/agents/worktrees/generated/currentWorktrees.documents",
  "features/agents/worktrees/generated/moduleFileDiff.documents",
  "features/agents/worktrees/generated/worktreeChanges.documents",
  "features/agents/worktrees/generated/worktreeFileDiff.documents",
  "features/agents/worktrees/generated/worktreeMergePreview.documents",
  "features/agents/worktrees/generated/worktreeMergeRecovery.documents",
  "features/agents/worktrees/generated/worktreeStatus.documents",
  "features/agents/worktrees/internal/changesTransport",
  "features/agents/worktrees/internal/createTransport",
  "features/agents/worktrees/internal/discardTransport",
  "features/agents/worktrees/internal/operationId",
  "features/agents/worktrees/internal/types",
  "features/documents/documentLabel",
  "features/documents/documentRegistry",
  "features/documents/documentSave",
  "features/documents/generated/documentRegistry.documents",
  "features/projects/modulePresentation",
  "features/settings/generated/launchChoices.documents",
  "features/settings/launch-choices/launchChoices",
  "features/work-items/findingLocation",
  "features/work-items/generated/ticketHistory.documents",
  "features/work-items/generated/workItems.documents",
  "features/work-items/internal/runNowTransport",
  "features/work-items/issueAdapter",
  "features/work-items/runNowEligibility",
  "features/work-items/selectors/fuzzyMatch",
  "features/workflows/internal/launchBindingUpsert",
  "features/workflows/internal/resolveStageSkillSave",
  "features/workflows/internal/workflowPolicyMutations",
  "features/workflows/queries/scopedWorkflowSettings",
  "features/workflows/selectors/workflowMoves",
  "features/workflows/skillAvailability/transport",
  "features/workflows/workflowMembership",
]);

function walk(dir: string, out: string[] = []): string[] {
  for (const name of readdirSync(dir)) {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) walk(path, out);
    else if (/\.(ts|tsx)$/.test(name)) out.push(path);
  }
  return out;
}

function importSpecifiers(source: string): string[] {
  const out: string[] = [];
  const pattern = /(?:from\s+|import\s*\(\s*|vi\.(?:mock|importActual)\s*\(\s*)["']([^"']+)["']/g;
  let match: RegExpExecArray | null;
  while ((match = pattern.exec(source))) {
    if (match[1].startsWith(".")) out.push(match[1]);
  }
  return out;
}

function productRoot(path: string): string | null {
  return PRODUCT_ROOTS.find(
    (root) => path === root || path.startsWith(`${root}/`),
  ) ?? null;
}

describe("module boundaries", () => {
  it("keeps headless WorkTracker features independent of app UI", () => {
    const violations: string[] = [];
    for (const root of ["projects", "work-items", "workflows"] as const) {
      for (const file of walk(join(SRC, "features", root))) {
        if (file.includes(".test.")) continue;
        const importer = relative(SRC, file).replace(/\\/g, "/");
        for (const specifier of importSpecifiers(readFileSync(file, "utf8"))) {
          const target = relative(SRC, resolve(dirname(file), specifier)).replace(/\\/g, "/");
          if (target.startsWith("app/")) violations.push(`${importer} imports app UI ${target}`);
        }
      }
    }
    expect(violations).toEqual([]);
  });

  it("makes app consumers use WorkTracker feature indexes", () => {
    const violations: string[] = [];
    const workTrackerRoots = [
      "features/projects",
      "features/work-items",
      "features/workflows",
    ];
    for (const file of walk(join(SRC, "app"))) {
      if (file.includes("/__tests__/") || file.includes(".test.")) continue;
      const importer = relative(SRC, file).replace(/\\/g, "/");
      for (const specifier of importSpecifiers(readFileSync(file, "utf8"))) {
        const target = relative(SRC, resolve(dirname(file), specifier))
          .replace(/\\/g, "/")
          .replace(/\.(?:ts|tsx)$/, "");
        for (const root of workTrackerRoots) {
          if (target.startsWith(`${root}/`)) {
            violations.push(`${importer} reaches past ${root}/index.ts into ${target}`);
          }
        }
      }
    }
    expect(violations).toEqual([]);
  });

  it("keeps the WorkTracker data-layer shape explicit", () => {
    const expectedDirectories = {
      projects: ["operations", "generated", "queries"],
      "work-items": ["operations", "generated", "queries", "selectors"],
      workflows: ["operations", "generated", "queries", "selectors"],
    } as const;

    for (const [root, directories] of Object.entries(expectedDirectories)) {
      for (const directory of directories) {
        expect(statSync(join(SRC, "features", root, directory)).isDirectory()).toBe(true);
      }
      expect(statSync(join(SRC, "features", root, "index.ts")).isFile()).toBe(true);
    }
  });

  it("makes the visible Studio composition readable from the app tree", () => {
    const expectedImports: Record<string, string[]> = {
      "app/StudioApp.tsx": ["./shell/StudioShell"],
      "app/shell/StudioShell.tsx": ["./StudioLayout"],
      "app/shell/StudioLayout.tsx": [
        "../../features/module-manager/ModuleManager",
        "./ticket-workspace/TicketWorkspace",
      ],
      "app/shell/ticket-workspace/TicketWorkspace.tsx": [
        "./tasks/TasksPane",
        "./selected-ticket/SelectedTicket",
      ],
    };

    for (const [file, imports] of Object.entries(expectedImports)) {
      const source = readFileSync(join(SRC, file), "utf8");
      for (const specifier of imports) expect(source).toContain(specifier);
    }
  });

  it("keeps shared modules independent of app and product code", () => {
    const violations: string[] = [];
    for (const file of walk(join(SRC, "shared"))) {
      const importer = relative(SRC, file).replace(/\\/g, "/");
      if (importer.includes(".test.")) continue;
      for (const specifier of importSpecifiers(readFileSync(file, "utf8"))) {
        const target = relative(SRC, resolve(dirname(file), specifier)).replace(/\\/g, "/");
        if (target.startsWith("app/") || target.startsWith("features/")) {
          violations.push(`${importer} imports upward into ${target}`);
        }
      }
    }
    expect(violations).toEqual([]);
  });

  it("cross-product imports use an explicit public entrypoint", () => {
    const violations: string[] = [];
    const sprintAgentEntrypoints = new Set([
      "features/agents/api/agentApi",
      "features/agents/status",
      "features/agents/terminal",
    ]);
    for (const file of walk(SRC)) {
      const importer = relative(SRC, file).replace(/\\/g, "/");
      if (importer.startsWith("test/") || importer.includes("/__tests__/") || importer.includes(".test.")) continue;
      const importerRoot = productRoot(importer);
      for (const specifier of importSpecifiers(readFileSync(file, "utf8"))) {
        const target = relative(SRC, resolve(dirname(file), specifier))
          .replace(/\\/g, "/")
          .replace(/\.(?:ts|tsx)$/, "");
        const targetRoot = productRoot(target);
        if (!targetRoot || targetRoot === importerRoot) continue;
        if (importerRoot === "features/sprints" && targetRoot === "features/agents"
          && !sprintAgentEntrypoints.has(target)) {
          violations.push(`${importer} imports unapproved agent entrypoint ${target}`);
        } else if (!PUBLIC_ENTRYPOINTS.has(target)
          && !(importer.startsWith("phone/") && PHONE_ENTRYPOINTS.has(target))) {
          violations.push(`${importer} imports private module ${target}`);
        }
      }
    }
    expect(violations).toEqual([]);
  });

  it("contains no legacy catch-all or pre-boundary directories", () => {
    const legacy = [
      "agentstatus", "studio", "docs", "fields", "issue", "kit", "lib", "lifecycle",
      "modal", "prompts", "shell", "stores", "terminal", "workitems", "worktree",
    ];
    const present = legacy.filter((name) => {
      try {
        return statSync(join(SRC, name)).isDirectory();
      } catch {
        return false;
      }
    });
    expect(present).toEqual([]);
  });

  it("uses named interfaces instead of export-star barrels", () => {
    const violations = walk(SRC)
      .filter((file) => {
        const path = relative(SRC, file).replace(/\\/g, "/");
        return !path.startsWith("test/") && !path.includes("/__tests__/") && !path.includes(".test.");
      })
      .filter((file) => /\bexport\s+(?:type\s+)?\*/.test(readFileSync(file, "utf8")))
      .map((file) => relative(SRC, file).replace(/\\/g, "/"));
    expect(violations).toEqual([]);
  });
});
