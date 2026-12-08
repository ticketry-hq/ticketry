import { describe, expect, it } from "vitest";
import { phoneOverview } from "../../test/phoneAccessFixture";
import { PHONE_COPY } from "./phonePairingCopy";
import {
  connectDeviceCommand,
  shellQuote,
  t3ConnectSteps,
  tailscaleRemoveCommand,
  tailscaleSteps,
} from "./phoneRouteGuide";

const overview = phoneOverview();

describe("phone route guide", () => {
  it("uses the running sidecar's port from the overview, not a fixed one", () => {
    const steps = tailscaleSteps(overview.tailscale, null, PHONE_COPY.tailscale);
    expect(steps.map((step) => step.command).filter(Boolean).join("\n")).toContain("47912");
    expect(steps.map((step) => step.command).join("\n")).not.toContain("47830");
  });

  it("puts the 8443 alternative first when the address reached another T3 server", () => {
    const steps = tailscaleSteps(overview.tailscale, null, PHONE_COPY.tailscale, { alternateFirst: true });
    expect(steps[1]?.command).toBe(overview.tailscale.alternateCommand);
  });

  it("removes the port the saved address uses", () => {
    expect(tailscaleRemoveCommand(overview.tailscale, "https://mac.tail.ts.net:8443")).toContain("--https=8443");
    expect(tailscaleRemoveCommand(overview.tailscale, "https://mac.tail.ts.net")).toContain("--https=443");
  });

  it("names the pinned t3 and the sidecar's home in every T3 Connect command, never a bare t3", () => {
    const commands = [
      ...t3ConnectSteps(overview.connectGuide, PHONE_COPY.connect).flatMap((step) => step.command ?? []),
      connectDeviceCommand(overview.connectGuide),
    ];
    expect(commands).toHaveLength(4);
    for (const command of commands) {
      expect(command).toMatch(/^T3CODE_HOME='\/Users\/me\/Library\/Application Support\/Ticketry\/t3' '\/Applications\/Ticketry\.app\/Contents\/Resources\/t3' /);
      expect(command).toMatch(/ --base-dir '\/Users\/me\/Library\/Application Support\/Ticketry\/t3'$/);
    }
    const restart = t3ConnectSteps(overview.connectGuide, PHONE_COPY.connect)[2];
    expect(restart).toMatchObject({ restartButton: true });
    expect(restart?.command).toBeUndefined();
  });

  it("quotes a path with a space and a single quote", () => {
    expect(shellQuote("/a b/it's")).toBe("'/a b/it'\\''s'");
  });
});
