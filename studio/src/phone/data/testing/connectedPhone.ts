import { expect, vi } from "vitest";

import type { RunHoldingPayload } from "../../../features/agents/status/types";
import { createPhoneActions } from "../actions/phoneActions";
import type { MoveOption, PhoneActions } from "../phoneData";
import { createPhoneSession, usePhoneSession, type PhoneSession } from "../phoneSession";
import { FakeMac, SAMPLE_MAC } from "./fakePhoneLink";

export interface ConnectedPhone {
  readonly mac: FakeMac;
  readonly session: PhoneSession;
  readonly actions: PhoneActions;
  /** The moves the board offers. */
  moves: MoveOption[];
  readonly onSpoke: ReturnType<typeof vi.fn>;
  stop(): void;
}

/** A phone that is live, with these runs on its board. */
export async function connectedPhone(...runs: RunHoldingPayload[]): Promise<ConnectedPhone> {
  const mac = new FakeMac();
  const session = createPhoneSession(mac.link, SAMPLE_MAC);
  const stop = session.start();
  await vi.waitFor(() => expect(mac.streams).toHaveLength(1));
  mac.stream.snapshot(...runs);
  mac.stream.caughtUp();
  await vi.waitFor(() => expect(usePhoneSession.getState().connection.state).toBe("live"));
  const onSpoke = vi.fn();
  const phone: ConnectedPhone = {
    mac,
    session,
    moves: [],
    onSpoke,
    stop,
    actions: createPhoneActions({
      link: mac.link,
      connection: () => usePhoneSession.getState().connection,
      projectId: () => usePhoneSession.getState().projectId,
      moveOptions: () => phone.moves,
      reloadTickets: () => session.reloadTickets(),
      reloadConversations: () => session.reloadConversations(),
      onSpoke,
    }),
  };
  return phone;
}
