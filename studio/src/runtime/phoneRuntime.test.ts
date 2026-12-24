import { gql } from "@apollo/client";
import { describe, expect, it, vi } from "vitest";

import { PhoneLinkError } from "../phone/link/phoneLink";
import { FakeMac, MacRefusal } from "../phone/data/testing/fakePhoneLink";
import { studioApolloClient } from "../shared/apollo/client";
import { initializeStudioRuntime, statusStreamTransport, studioRuntime } from ".";
import { createPhoneRuntime } from "./phoneRuntime";

const Sample = gql`query Sample { sample }`;

function installed() {
  const mac = new FakeMac();
  mac.answers.Sample = () => ({ sample: "yes" });
  initializeStudioRuntime(createPhoneRuntime(mac.link));
  return mac;
}

describe("the runtime on the phone", () => {
  it("carries the shared client's reads and the live stream over the phone link", async () => {
    const mac = installed();
    const { data } = await studioApolloClient().query({ query: Sample });
    expect(data).toEqual({ sample: "yes" });
    expect(mac.calls).toEqual([{ name: "Sample", variables: {} }]);
    expect(statusStreamTransport()?.()).toBe(mac.link.graphQl);
    // The cache outlives a render only while the transport is the same one.
    expect(studioApolloClient()).toBe(studioApolloClient());
  });

  it("carries shared writes, and keeps a refusal's code and a lost link's kind", async () => {
    const mac = installed();
    const write = () => studioRuntime().writeWorkTracker({
      graphQl: (execute) => execute(Sample as never, {} as never),
    });
    await expect(write()).resolves.toEqual({ sample: "yes" });
    mac.answers.Sample = () => { throw new MacRefusal("ticket_closed"); };
    await expect(write()).rejects.toMatchObject({ code: "ticket_closed" });
    mac.failure = new PhoneLinkError("unreachable", "");
    await expect(write()).rejects.toBe(mac.failure);
  });

  it("offers nothing that belongs to the Mac", async () => {
    installed();
    const runtime = studioRuntime();
    expect(runtime.platform).toBe("phone");
    expect(runtime.capabilities).toMatchObject({
      nativeTerminal: false, nativeFolderPicker: false, appUpdates: false,
    });
    await expect(runtime.pickFolder()).resolves.toBeNull();
    await expect(runtime.retryServices()).rejects.toThrow("only in Ticketry on the Mac");
    const health = vi.fn();
    runtime.subscribeServiceHealth(health)();
    expect(health).toHaveBeenCalledWith(expect.objectContaining({ state: "ready" }));
  });
});
