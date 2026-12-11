import { act, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { seedModuleLinks } from "../features/module-links";
import { loadProjects, useStudioStore } from "../features/projects";
import { readAndAdoptResumePoint, watchResumePoint } from "../features/resume-point/controller";
import { readLocalChoice } from "../features/resume-point/localChoice";
import {
  readStudioWorkspaceTarget, rememberStudioWorkspaceTarget,
} from "../features/workspace-state/studioWorkspaceTarget";
import { documentOperationName } from "../graphql-foundation/typedDocument";
import { useClientStore } from "../state/clientStore";
import { readTaskSelections } from "../state/persistence";
import { fixture, mountStudio, workItem } from "./seam";

// A Resume point must never replace a newer choice this Mac made. The save is
// debounced, so a reload, quit or lost write can leave the stored point older
// than this Mac's own tab or ticket; the next start must keep the local choice.
const PROJECT = "project-1";
const MODULE = "module-1";
const IDS = ["story-1", "story-2"];
const DESIGN = { kind: "doc", relPath: "DESIGN.md" } as const;
const NOTES = { kind: "doc", relPath: "NOTES.md" } as const;

type Row = { scope: string; key: string; value: unknown; updated_at: string };
let stored: Row;
let updates: unknown[];
let holdWrites = false;
let failLoads = false;
let releaseWrites: Array<() => void> = [];
let spies: Array<{ mockRestore(): void }> = [];

const point = (ticket: string, tab: unknown) => ({
  projectId: PROJECT, moduleId: MODULE,
  selectedTicketByModule: { [MODULE]: ticket },
  activeTabByTicket: { [ticket]: tab },
});
const row = (value: unknown, updatedAt: number): Row => ({
  scope: "person:resume-test", key: "resume_point", value,
  updated_at: new Date(updatedAt).toISOString(),
});
const settle = (ms: number) => act(async () => { await new Promise((resolve) => setTimeout(resolve, ms)); });

beforeEach(() => {
  updates = [];
  holdWrites = false;
  failLoads = false;
  releaseWrites = [];
  stored = row(point(IDS[0], { kind: "details" }), Date.now() - 60_000);
  spies = [
    vi.spyOn(document, "visibilityState", "get").mockReturnValue("visible"),
    vi.spyOn(document, "hasFocus").mockReturnValue(true),
  ];
});
afterEach(() => { for (const spy of spies) spy.mockRestore(); });

async function startSession() {
  const http = fixture();
  http.tree(MODULE, { order: IDS, rootIds: IDS, children: { "story-1": [], "story-2": [] } });
  http.workItems(IDS.map((id) => workItem({ id, name: id })));
  mountStudio({
    http,
    selectedTaskId: IDS[0],
    graphQlExecute: async (document, variables) => {
      const operation = documentOperationName(document);
      if (operation === "LoadResumePoint") {
        if (failLoads) throw new TypeError("Resume point read failed");
        return { resume_point_setting: { __typename: "KeybindingSetting", ...stored } } as never;
      }
      if (operation === "UpdateResumePoint") {
        const value = (variables as { value: unknown }).value;
        updates.push(value);
        // The server commits the write at its own clock, later than this Mac's.
        stored = row(value, Date.now() + 60_000);
        const reply = stored;
        if (holdWrites) await new Promise<void>((resolve) => releaseWrites.push(resolve));
        return { update_resume_point_setting: { __typename: "KeybindingSetting", ...reply } } as never;
      }
      return http.executeGraphQl(document, variables);
    },
  });
  await act(async () => {
    await loadProjects();
    seedModuleLinks([{ id: "resume-fixture", moduleId: MODULE, path: "/tmp/resume-fixture" }]);
  });
  const stop = watchResumePoint();
  // Activation adopts the stored point; wait for its last step and any save.
  await waitFor(() => expect(useClientStore.getState().workspaces[IDS[0]]?.resumeRevision).toBeGreaterThan(0));
  await settle(400);
  return stop;
}

function chooseTab(target: typeof DESIGN | typeof NOTES) {
  act(() => {
    useClientStore.getState().setActiveDoc(IDS[0], target.relPath);
    rememberStudioWorkspaceTarget(IDS[0], target);
  });
}

it("leaves the pending choice and its save deadline alone when the Resume point stays the same", async () => {
  const details = { kind: "details" } as const;
  const withSecondTab = (tab: unknown) => ({
    ...point(IDS[0], tab),
    activeTabByTicket: { [IDS[0]]: tab, [IDS[1]]: details },
  });
  stored = { ...stored, value: withSecondTab(details) };
  const stop = await startSession();
  vi.useFakeTimers();
  try {
    const before = updates.length;
    chooseTab(DESIGN);
    const choice = readLocalChoice();
    expect(choice).not.toBeNull();
    await act(async () => { await vi.advanceTimersByTimeAsync(100); });
    await act(async () => {
      useClientStore.getState().invalidateWorkspaceIntent(IDS[0]);
      // Touching the same tab changes storage recency, leaving the map's values equal.
      rememberStudioWorkspaceTarget(IDS[1], details);
    });
    expect(readLocalChoice()).toEqual(choice);
    await act(async () => { await vi.advanceTimersByTimeAsync(100); });
    expect(updates.slice(before)).toEqual([withSecondTab(DESIGN)]);
    expect(readLocalChoice()).toBeNull();
  } finally {
    stop();
    vi.useRealTimers();
  }
});

/** The page goes away before its debounced save runs; memory starts empty. */
async function reloadAndStart() {
  useStudioStore.setState({ selectedProjectId: null });
  useClientStore.setState({ selectedModuleId: null, selectedTaskId: null });
  let adopted = false;
  await act(async () => { adopted = await readAndAdoptResumePoint(() => true); });
  return adopted;
}

it("keeps this Mac's newer tab when the page reloads before its save lands", async () => {
  const stop = await startSession();
  chooseTab(DESIGN);
  stop();

  expect(await reloadAndStart()).toBe(true);
  expect(readStudioWorkspaceTarget(IDS[0])).toEqual(DESIGN);
  expect(useStudioStore.getState().selectedProjectId).toBe(PROJECT);
  expect(readTaskSelections()[MODULE]).toBe(IDS[0]);

  // The next session writes the kept choice so other Macs can resume it.
  const next = watchResumePoint();
  try {
    await waitFor(() => expect(updates.at(-1)).toMatchObject({ activeTabByTicket: { [IDS[0]]: DESIGN } }));
  } finally {
    next();
  }
});

it("keeps this Mac's newer tab when its own older write lands after the reload", async () => {
  const stop = await startSession();
  holdWrites = true;
  chooseTab(NOTES);
  await waitFor(() => expect(updates.at(-1)).toMatchObject({ activeTabByTicket: { [IDS[0]]: NOTES } }));
  chooseTab(DESIGN);
  stop();
  for (const release of releaseWrites) release();
  holdWrites = false;

  expect(await reloadAndStart()).toBe(true);
  expect(readStudioWorkspaceTarget(IDS[0])).toEqual(DESIGN);
});

it.each([60_000, -120_000])("adopts another Mac's later point with a clock offset of %i ms", async (offset) => {
  const stop = await startSession();
  chooseTab(DESIGN);
  stop();
  stored = row(point(IDS[1], { kind: "details" }), Date.now() + offset);

  expect(await reloadAndStart()).toBe(true);
  await waitFor(() => expect(useClientStore.getState().selectedTaskId).toBe(IDS[1]));
  expect(readTaskSelections()[MODULE]).toBe(IDS[1]);
});

it("saves a pending choice as soon as the page is hidden away", async () => {
  const stop = await startSession();
  try {
    const before = updates.length;
    chooseTab(DESIGN);
    act(() => { window.dispatchEvent(new Event("pagehide")); });
    // No timer may run: only the flush can have written by now.
    await act(async () => { for (let turn = 0; turn < 10; turn += 1) await Promise.resolve(); });
    expect(updates.length).toBeGreaterThan(before);
    expect(updates.at(-1)).toMatchObject({ activeTabByTicket: { [IDS[0]]: DESIGN } });
  } finally {
    stop();
  }
});

it("opens this Mac's newer choice when startup in the background chose the default project", async () => {
  const stop = await startSession();
  chooseTab(DESIGN);
  stop();
  // Startup skipped the point while unfocused and opened the project alone.
  useClientStore.setState({ selectedModuleId: null, selectedTaskId: null });

  let adopted = false;
  await act(async () => { adopted = await readAndAdoptResumePoint(() => true); });
  expect(adopted).toBe(true);
  await waitFor(() => expect(useClientStore.getState().selectedModuleId).toBe(MODULE));
  expect(readStudioWorkspaceTarget(IDS[0])).toEqual(DESIGN);
});

it("does not write an unsaved choice when the stored point cannot be read", async () => {
  const stop = await startSession();
  chooseTab(DESIGN);
  stop();
  // Another Mac may have written since; an unread point is never overwritten.
  stored = row(point(IDS[1], { kind: "details" }), Date.now() + 60_000);
  failLoads = true;
  const before = updates.length;

  const next = watchResumePoint();
  try {
    await settle(400);
    expect(updates.length).toBe(before);
    const pending = readLocalChoice();
    expect(pending).not.toBeNull();
    await act(async () => {
      useClientStore.getState().invalidateWorkspaceIntent(IDS[0]);
    });
    expect(readLocalChoice()).toEqual(pending);
    await settle(300);
    expect(updates.length).toBe(before);
    failLoads = false;
    // Once the point can be read, another Mac's later write is adopted.
    act(() => { window.dispatchEvent(new Event("focus")); });
    await waitFor(() => expect(useClientStore.getState().selectedTaskId).toBe(IDS[1]));
  } finally {
    next();
  }
});
