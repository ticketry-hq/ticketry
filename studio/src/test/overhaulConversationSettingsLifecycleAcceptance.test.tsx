import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import { useModalStore } from "../app/modal/modalStore";
import { documentOperationName } from "../graphql-foundation/typedDocument";
import { ConversationConfigurationPanel } from "../features/settings";
import { SettingsModal } from "../features/studio/modals/SettingsModal";
import { installDesktopGraphQlRuntime } from "./desktopGraphQlRuntime";

interface StoredInstantLaunch {
  initial_prompt: string;
  auto_close: boolean;
}

function settingRow(value: StoredInstantLaunch, updatedAt: string) {
  return {
    __typename: "KeybindingSetting",
    scope: "host",
    key: "instant_launch",
    value,
    updated_at: updatedAt,
  };
}

/**
 * A host setting store behind the desktop GraphQL runtime transport. `held`
 * keeps the first read or the first save open until the test releases it.
 */
function installInstantLaunchStore(
  initial: StoredInstantLaunch,
  held: { read?: Promise<void>; save?: Promise<void> } = {},
) {
  let stored = initial;
  let pendingRead = held.read;
  let pendingSave = held.save;
  const saves: unknown[] = [];
  const operations = installDesktopGraphQlRuntime(async (document, variables) => {
    const operation = documentOperationName(document);
    if (operation === "LoadInstantLaunchSetting") {
      const held = pendingRead;
      pendingRead = undefined;
      await held;
      return {
        instant_launch_setting: settingRow(stored, "2026-10-12T10:00:00Z"),
      } as never;
    }
    if (operation === "UpdateInstantLaunchSetting") {
      saves.push(variables);
      const heldSave = pendingSave;
      pendingSave = undefined;
      await heldSave;
      const input = variables as { initialPrompt: string; autoClose: boolean };
      stored = { initial_prompt: input.initialPrompt, auto_close: input.autoClose };
      return {
        update_instant_launch_setting: settingRow(stored, "2026-10-12T11:00:00Z"),
      } as never;
    }
    return {} as never;
  });
  const reads = () =>
    operations.filter((entry) => entry.operationName === "LoadInstantLaunchSetting");
  return { saves, reads, stored: () => stored };
}

const promptBox = () =>
  screen.findByRole("textbox", { name: "Conversation starter prompt" });
const saveButton = () =>
  screen.getByRole("button", { name: "Save conversation settings" });

describe("overhaul acceptance — Conversations settings on Apollo and the shared lifecycle", () => {
  beforeEach(() => {
    useModalStore.setState({
      modalStack: [{ type: "settings" }],
      presentedNoticeIds: new Set(),
    });
  });

  it("[overhaul-870] a delayed load keeps the panel disabled, then focuses the prompt in the overlay", async () => {
    let releaseRead!: () => void;
    installInstantLaunchStore(
      { initial_prompt: "Keep changes local.", auto_close: false },
      { read: new Promise<void>((resolve) => {
        releaseRead = resolve;
      }) },
    );

    render(<ConversationConfigurationPanel onClose={() => {}} />);
    const prompt = await promptBox();
    expect(prompt).toBeDisabled();
    expect(prompt).toHaveValue("");
    expect(prompt).not.toHaveFocus();
    expect(saveButton()).toBeDisabled();
    expect(screen.getByRole("button", { name: "Discard" })).toBeDisabled();

    releaseRead();

    await waitFor(() => expect(prompt).toHaveValue("Keep changes local."));
    expect(prompt).toBeEnabled();
    await waitFor(() => expect(prompt).toHaveFocus());
    expect(saveButton()).toBeDisabled();
  });

  it("[overhaul-871] a remount within the same client shows the saved prompt from the cached read", async () => {
    const store = installInstantLaunchStore({
      initial_prompt: "Keep changes local.",
      auto_close: false,
    });

    const first = render(<ConversationConfigurationPanel onClose={() => {}} />);
    const prompt = await promptBox();
    await waitFor(() => expect(prompt).toHaveValue("Keep changes local."));
    fireEvent.change(prompt, { target: { value: "Run focused tests first." } });
    fireEvent.click(saveButton());
    expect(await screen.findByText("Conversation settings saved.")).toBeVisible();
    first.unmount();

    render(<ConversationConfigurationPanel onClose={() => {}} />);
    expect(await promptBox()).toHaveValue("Run focused tests first.");
    expect(store.reads()).toHaveLength(1);
    expect(saveButton()).toBeDisabled();
  });

  it("[overhaul-872] an authoritative change updates a clean panel and leaves a dirty one alone", async () => {
    installInstantLaunchStore({ initial_prompt: "Keep changes local.", auto_close: false });

    render(<SettingsModal />);
    fireEvent.click(screen.getByRole("tab", { name: "Conversations" }));
    const settingsPrompt = await promptBox();
    await waitFor(() => expect(settingsPrompt).toHaveValue("Keep changes local."));

    const overlay = render(<ConversationConfigurationPanel onClose={() => {}} />);
    const region = within(overlay.container);
    const overlayPrompt = await region.findByRole("textbox", {
      name: "Conversation starter prompt",
    });
    await waitFor(() => expect(overlayPrompt).toHaveValue("Keep changes local."));
    fireEvent.change(overlayPrompt, { target: { value: "Saved from the overlay." } });
    fireEvent.click(region.getByRole("button", { name: "Save conversation settings" }));
    expect(await region.findByText("Conversation settings saved.")).toBeVisible();

    await waitFor(() => expect(settingsPrompt).toHaveValue("Saved from the overlay."));

    fireEvent.change(settingsPrompt, { target: { value: "Typed in Settings." } });
    fireEvent.change(overlayPrompt, { target: { value: "Saved again." } });
    fireEvent.click(region.getByRole("button", { name: "Save conversation settings" }));
    await waitFor(() => expect(region.getByRole("button", {
      name: "Save conversation settings",
    })).toBeDisabled());
    expect(region.getByText("Conversation settings saved.")).toBeVisible();
    expect(settingsPrompt).toHaveValue("Typed in Settings.");
  });

  it("[overhaul-873] passes the stored auto-close through a save and renders no auto-close control", async () => {
    let releaseSave!: () => void;
    const store = installInstantLaunchStore(
      { initial_prompt: "Keep changes local.", auto_close: true },
      { save: new Promise<void>((resolve) => {
        releaseSave = resolve;
      }) },
    );

    render(<ConversationConfigurationPanel onClose={() => {}} />);
    const prompt = await promptBox();
    await waitFor(() => expect(prompt).toHaveValue("Keep changes local."));
    expect(screen.queryByRole("checkbox")).toBeNull();

    fireEvent.change(prompt, { target: { value: "Run focused tests first." } });
    fireEvent.click(saveButton());

    await waitFor(() => expect(prompt).toBeDisabled());
    expect(saveButton()).toHaveTextContent("Saving…");
    expect(saveButton()).toBeDisabled();
    releaseSave();

    expect(await screen.findByText("Conversation settings saved.")).toBeVisible();
    expect(prompt).toBeEnabled();
    expect(store.saves).toEqual([
      { initialPrompt: "Run focused tests first.", autoClose: true },
    ]);
    expect(store.stored()).toEqual({
      initial_prompt: "Run focused tests first.",
      auto_close: true,
    });
    expect(screen.queryByRole("checkbox")).toBeNull();
  });

  it("[overhaul-874] leaving the Conversations tab or closing Settings does not save the draft", async () => {
    const store = installInstantLaunchStore({
      initial_prompt: "Keep changes local.",
      auto_close: false,
    });

    render(<SettingsModal />);
    fireEvent.click(screen.getByRole("tab", { name: "Conversations" }));
    const prompt = await promptBox();
    await waitFor(() => expect(prompt).toHaveValue("Keep changes local."));
    fireEvent.change(prompt, { target: { value: "Unsaved draft." } });

    fireEvent.click(screen.getByRole("tab", { name: "Keyboard shortcuts" }));
    fireEvent.click(screen.getByRole("tab", { name: "Conversations" }));
    expect(await promptBox()).toHaveValue("Keep changes local.");

    fireEvent.change(await promptBox(), { target: { value: "Another unsaved draft." } });
    fireEvent.click(screen.getByRole("button", { name: "Close dialog" }));
    await waitFor(() => expect(useModalStore.getState().modalStack).toEqual([]));

    expect(store.saves).toEqual([]);
    expect(store.stored().initial_prompt).toBe("Keep changes local.");
  });
});
