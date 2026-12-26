import { act, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it } from "vitest";

import { usePhoneBoard } from "../board/usePhoneBoard";
import { connectedPhone, type ConnectedPhone } from "../testing/connectedPhone";
import { sampleId } from "../testing/sampleProject";
import { sampleConversationRow, sampleConversationRun } from "../testing/sampleRun";
import { useThreadTitle } from "./useThreadTitle";

let phone: ConnectedPhone;
let threadTitle: string | null;

/** An open chat, and the name its conversation has on the board. */
const open = (runId: string, live = true) => renderHook(() => {
  useThreadTitle(runId, live);
  return usePhoneBoard(sampleId("project", 1))?.board.conversationById.get(runId)?.title;
});
const asked = () => phone.mac.count("InstantRunTicketTitle");

beforeEach(async () => {
  phone = await connectedPhone(
    sampleConversationRun("codex", { agent: "codex" }), sampleConversationRun("claude"),
    sampleConversationRun("named", { agent: "codex" }),
  );
  phone.mac.conversations = [
    sampleConversationRow("codex", { title: "Untitled instant chat" }), sampleConversationRow("claude"),
    sampleConversationRow("named", { title: "Mine", user_title: "Mine" }),
  ];
  phone.mac.answers.InstantRunTicketTitle = () => ({ title: threadTitle });
  await phone.session.reloadConversations();
});

afterEach(() => phone.stop());

it("shows the name Codex gave the thread, and asks again as the run moves on", async () => {
  threadTitle = null;
  const { result } = open("codex");
  await waitFor(() => expect(asked()).toBe(1));
  expect(result.current).toBe("Untitled conversation");
  threadTitle = "Colour of the sky";
  await act(async () => phone.mac.stream.event(2, "agent_run.lifecycle", {
    agentRunId: "codex", state: "turn_complete", occurredAt: "2026-08-22T10:09:00Z",
  }));
  await waitFor(() => expect(result.current).toBe("Colour of the sky"));
  // The Mac's list still has no name for it.
  await act(() => phone.session.reloadConversations());
  expect(result.current).toBe("Colour of the sky");
});

it.each(["Mine", "Untitled instant chat"])("never covers the name %s that the person gave", async (name) => {
  phone.mac.conversations = [sampleConversationRow("named", { title: name, user_title: name })];
  await phone.session.reloadConversations();
  threadTitle = "Colour of the sky";
  const { result } = open("named");
  await waitFor(() => expect(asked()).toBe(1));
  await act(async () => {});
  expect(result.current).toBe(name);
});

it("asks for no other agent's, and not while offline", async () => {
  open("claude");
  open("codex", false);
  await act(async () => {});
  expect(asked()).toBe(0);
});
