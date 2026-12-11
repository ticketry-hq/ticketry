import { afterEach, describe, expect, it, vi } from "vitest";
import { useClientStore } from "../../state/clientStore";
import { startRunNow } from "./runNow";
import { registerRunNowCommand, startRunNowForSelectedItem } from "./runNowShortcut";

vi.mock("./runNow", () => ({ startRunNow: vi.fn(() => true) }));

describe("Run now shortcut", () => {
  afterEach(() => {
    useClientStore.setState({ selectedTaskId: null, selectedModuleId: null });
    vi.clearAllMocks();
  });

  it("runs the selected item's registered action instead of launching directly", () => {
    const command = vi.fn();
    const other = vi.fn();
    const stop = registerRunNowCommand("story-1", command);
    registerRunNowCommand("story-2", other)();
    useClientStore.setState({ selectedTaskId: "story-1" });

    expect(startRunNowForSelectedItem()).toBe(true);
    expect(command).toHaveBeenCalledOnce();
    expect(other).not.toHaveBeenCalled();
    expect(startRunNow).not.toHaveBeenCalled();

    // A replaced registration is not removed by the earlier cleanup.
    const replacement = vi.fn();
    const stopReplacement = registerRunNowCommand("story-1", replacement);
    stop();
    startRunNowForSelectedItem();
    expect(replacement).toHaveBeenCalledOnce();
    stopReplacement();
  });
});
