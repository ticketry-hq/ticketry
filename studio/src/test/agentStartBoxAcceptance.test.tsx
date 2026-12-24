import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { AgentStartBox, StageStartChoices } from "../features/agent-start";
import { clearStartDraft } from "../features/agent-start/startDraft";
import { readStartOptions } from "../features/agent-start/startOptions";
import { BoardSharingConnection } from "../features/board-sharing/boardSharingState";
import { documentOperationName } from "../graphql-foundation/typedDocument";
import type { BoardSharingRuntime, BoardSharingStatus } from "../runtime/boardSharing";
import type { LaunchOptions, SilentApp, WaitingLaunch } from "../runtime/launchOptions";
import type { WorkItem } from "../shared/api/types";
import { fixture, mountStudio } from "./seam";
import { launchOptions } from "./startOptionsFixture";

const STATUS: BoardSharingStatus = {
  enabled: true,
  localMacId: "book",
  readiness: {
    kind: "available",
    macs: [{ linkId: "mini-link", boardMacId: "mini", name: "Mac mini", missing: [], board: "reachable" }],
  },
  peers: { mini: { kind: "in-step", acceptsRemoteLaunches: true } },
};

const task = { id: "story-1", project_id: "project-1", issue_type: "story", state: "state-1" } as WorkItem;

function mount(
  { children, saved = {}, waiting = null, options = async () => launchOptions }: {
    children?: ReactNode; saved?: object; waiting?: WaitingLaunch | null; options?: () => Promise<LaunchOptions>;
  } = {},
) {
  const launchOnMac = vi.fn<NonNullable<BoardSharingRuntime["launchOnMac"]>>()
    .mockResolvedValue({ kind: "launched", runId: "run-1", host: "t3_thread" });
  const saves: Array<{ target: string; value: unknown }> = [];
  const setting = (value: unknown) => ({
    __typename: "AppSetting", scope: "user", key: "launch_choices", value, updated_at: "2026-12-22T00:00:00Z",
  });
  const http = fixture();
  http.tree("module-1", { rootIds: [], children: {}, order: [] });
  mountStudio({
    http,
    boardSharing: {
      subscribe(listener) {
        listener(STATUS);
        return () => {};
      },
      launchOnMac,
      activate: async () => {},
      previewJoin: async () => ({ people: [] }),
      join: async () => ({ backupPath: "unused" }),
      leave: async () => {},
    },
    runtimeExtensions: { launchOptions: { read: options, waiting: async () => waiting } },
    children: (
      <>
        <BoardSharingConnection />
        {children ?? (
          <AgentStartBox task={task} moduleId="module-1" stageName="Implement"
            binding={{ agent: "claude", model: "opus", reasoning: "high" }} onOpenRun={vi.fn()} />
        )}
      </>
    ),
    graphQlExecute: async (document, variables) => {
      const operation = documentOperationName(document);
      if (operation === "LoadLaunchChoices") return { launch_choice_setting: setting(saved) } as never;
      if (operation === "UpdateLaunchChoice") {
        const save = variables as unknown as { target: string; value: unknown };
        saves.push(save);
        return { update_launch_choice_setting: setting(saved) } as never;
      }
      if (operation === "LoadBoardModuleRepositories") {
        return { boardModuleFolderPresence: {
          __typename: "BoardModuleFolderPresenceConnection",
          nodes: [{ __typename: "BoardModuleFolderPresence", boardMacId: "mini", repositoryAddress: null }],
        } } as never;
      }
      return http.executeGraphQl(document, variables);
    },
  });
  return { launchOnMac, saves };
}

const button = (name: string | RegExp) => screen.getByRole("button", { name });
const ready = async () => {
  await act(() => readStartOptions());
  await screen.findByRole("button", { name: /^Model: Opus 5\.6/ });
};
const pickModel = (search: string) => {
  fireEvent.click(button(/^Model: /));
  const input = screen.getByRole("combobox", { name: "Search models" });
  fireEvent.change(input, { target: { value: search } });
  fireEvent.keyDown(input, { key: "Enter" });
};
const choose = (menu: RegExp, item: string) => {
  fireEvent.click(button(menu));
  fireEvent.click(screen.getByRole("menuitemradio", { name: item }));
};

afterEach(() => clearStartDraft("story-1"));

describe("the start box", () => {
  it("picks a model by typing and keeps the picker's keyboard focus in the search", async () => {
    mount();
    await ready();
    fireEvent.click(button(/^Model: /));
    const input = screen.getByRole("combobox", { name: "Search models" });
    expect(input).toHaveFocus();
    expect(button("Favourites")).toHaveAttribute("aria-pressed", "true");
    fireEvent.change(input, { target: { value: "opus" } });
    expect(screen.getAllByRole("option").map((row) => row.getAttribute("aria-label"))).toEqual([
      "Opus 5.6 · Team", "Opus 5.5 · Team", "Opus 5.6 · EDS", "Opus 5.5 · Antigravity",
    ]);
    fireEvent.keyDown(input, { key: "ArrowDown" });
    fireEvent.keyDown(input, { key: "Enter" });
    expect(screen.queryByRole("dialog", { name: "Choose a model" })).toBeNull();
    // A terminal run uses this Mac’s own sign-in, so no account is named.
    expect(button("Model: Opus 5.5")).toHaveFocus();
  });

  it("never swaps a model the chosen Mac lacks, and starts there once one is picked", async () => {
    const { launchOnMac } = mount();
    await ready();
    pickModel("fable eds");
    choose(/^Run on: /, "Mac mini");

    expect(button("Model: Fable 5.2 · EDS, not on Mac mini")).toBeVisible();
    expect(screen.getByText("! Mac mini doesn’t have Fable 5.2 · EDS")).toBeVisible();
    expect(button("Run Implement")).toBeDisabled();
    expect(button("Just chat")).toBeDisabled();
    fireEvent.keyDown(screen.getByRole("textbox", { name: "Note for the agent" }), { key: "Enter", metaKey: true });
    expect(launchOnMac).not.toHaveBeenCalled();

    fireEvent.click(button("Choose a model"));
    expect(button("Favourites")).toBeVisible();
    fireEvent.change(screen.getByRole("combobox", { name: "Search models" }), { target: { value: "5.5" } });
    fireEvent.keyDown(screen.getByRole("combobox", { name: "Search models" }), { key: "Enter" });
    choose(/^Effort: /, "Max");
    fireEvent.change(screen.getByRole("textbox", { name: "Note for the agent" }), { target: { value: "Keep it small" } });
    fireEvent.keyDown(screen.getByRole("textbox", { name: "Note for the agent" }), { key: "Enter", metaKey: true });

    await waitFor(() => expect(launchOnMac).toHaveBeenCalledTimes(1));
    expect(launchOnMac.mock.calls[0]![0]).toMatchObject({
      boardMacId: "mini", issueId: "story-1", note: "Keep it small",
      choice: { provider: "claude", account: { id: "claude_team", name: "team" }, model: "claude-opus-5-5", reasoning: "max" },
    });
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Note for the agent" })).toHaveValue(""));
  });

  it.each<[SilentApp, string]>([
    ["ticketry", "Ticketry on Mac mini isn’t answering. Check that it’s open there."],
    ["t3Code", "T3 Code on Mac mini isn’t answering."],
    ["thisMac", "T3 Code on this Mac isn’t answering."],
  ])("names the app that is silent on a Mac that gave no answer (%s)", async (unanswered, reason) => {
    mount({
      options: async () => ({
        ...launchOptions,
        macs: launchOptions.macs.map((mac) => (mac.isLocal ? mac : { ...mac, reachable: false, unanswered, accounts: [] })),
      }),
    });
    await ready();
    fireEvent.click(button(/^Run on/));
    expect(await screen.findByText(reason, { exact: false })).toBeInTheDocument();
  });

  it("goes back to this Mac in one press", async () => {
    mount();
    await ready();
    pickModel("fable eds");
    choose(/^Run on: /, "Mac mini");
    fireEvent.click(button("Go back to MacBook Pro"));
    expect(button("Run on: MacBook Pro")).toBeVisible();
    expect(button("Run Implement")).toBeEnabled();
  });

  it("saves the model and Mac for the ticket, and nothing while it is just this run", async () => {
    const { saves } = mount();
    await ready();
    pickModel("5.5 team");
    expect(saves).toEqual([]);
    choose(/^Use this model and machine for: /, "This ticket and its children");
    await waitFor(() => expect(saves).toEqual([{
      target: "ticket:story-1",
      value: {
        choice: { provider: "claude", account: { id: "claude_2", name: "Team" }, model: "claude-opus-5-5", reasoning: "high" },
        macId: "book",
      },
    }]));
    expect(button("Use this model and machine for: This ticket and its children")).toBeVisible();
  });

  it("says why an automatic start is waiting", async () => {
    mount({ waiting: { stateId: "state-1", code: "launch_model_unavailable", message: "Mac mini doesn’t have Fable 5.2." } });
    await ready();
    expect(await screen.findByText("Mac mini doesn’t have Fable 5.2.")).toBeVisible();
  });
});

describe("a stage's own choice", () => {
  const stage = { issueTypeId: "story", stateId: "state-1" };

  it("sets the model and the Mac apart, each able to follow the default", async () => {
    const saved = { stages: { "story:state-1": { choice: { provider: "claude", model: "claude-fable-5-2" }, macId: "mini" } } };
    const { saves } = mount({ saved, children: <StageStartChoices {...stage} stageName="Implement" /> });
    await act(() => readStartOptions());
    expect(await screen.findByText(/Mac mini doesn’t have Fable 5\.2/)).toBeVisible();

    fireEvent.click(button("Use the one above"));
    await waitFor(() => expect(saves[0]).toEqual({ target: "stage:story:state-1", value: { macId: "mini" } }));
    fireEvent.click(button(/^Your Mac for Implement: Mac mini/));
    const menu = screen.getByRole("menu", { name: "Run on" });
    fireEvent.click(within(menu).getByRole("menuitemradio", { name: "This Mac (default)" }));
    await waitFor(() => expect(saves[1]).toEqual({
      target: "stage:story:state-1", value: { choice: { provider: "claude", model: "claude-fable-5-2" } },
    }));
  });
});
