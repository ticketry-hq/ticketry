import { act, fireEvent, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";

import { DEMO_CHATS, entries } from "../../demo/demoChats";
import { arrangeConversations } from "../../demo/demoConversations";
import type { DemoMac } from "../../demo/demoMac";
import { button, renderDemoPhone, tap } from "../../demo/renderDemoPhone";

beforeEach(() => localStorage.clear());

const ID = "c-plan";
const chat = (text: string) =>
  ({ ...DEMO_CHATS.working(), truncated: false, entries: entries("first", [["person", text]]) });
const open = (arrange: (mac: DemoMac) => void) =>
  renderDemoPhone({ screen: "conversation", runId: ID }, (mac) => {
    arrangeConversations(mac);
    arrange(mac);
  });

describe("a conversation's first message", () => {
  it("is in the open, and Show all shows it to its end", () => {
    const long = `${"Look at the build log. ".repeat(40)}And tell me who broke it.`;
    open((mac) => mac.setChat(ID, chat(long)));
    expect(screen.queryByRole("button", { name: "Show starting prompt" })).toBeNull();
    const words = screen.getByText(long);
    expect(words).toHaveClass("short");
    tap(button("Show all"));
    expect(words).not.toHaveClass("short");
    expect(words).toHaveTextContent(/And tell me who broke it\.$/);
  });

  it("is not taken for a reply with the same words, sent before the chat was here", async () => {
    const { mac } = open((demo) => {
      demo.change({ unreadChats: { [ID]: { status: "loading" } } });
      demo.failNext("reply", "Your Mac did not answer.");
    });
    fireEvent.change(screen.getByLabelText("Message Claude"), { target: { value: "Go on" } });
    tap(button("Send"));
    expect(await screen.findByText("Your Mac did not answer.")).toBeVisible();
    act(() => {
      mac.setChat(ID, chat("Go on"));
      mac.change({ unreadChats: {} });
    });
    expect(screen.getAllByText("Go on")).toHaveLength(2);
    tap(button("Retry"));
    await waitFor(() => expect(screen.queryByText("Your Mac did not answer.")).toBeNull());
    await waitFor(() => expect(screen.getAllByText("Go on")[1]).not.toHaveTextContent(/Sending|Sent/));
    expect(screen.getAllByText("Go on")).toHaveLength(2);
  });
});
