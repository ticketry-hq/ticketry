import { describe, expect, it } from "vitest";
import { blockingSentence, refusalSentence, SERVER_COPY } from "./chatServerCopy";
import { chatServerView } from "./chatServerView";
import { connectionFor, HOST_READY, HOST_UNREACHABLE, hostFailed, serverState } from "./chatServerTestHarness";

const PIN = "0.1.14";

describe("chat server view", () => {
  it("shows nothing extra while the built-in server is chosen and running", () => {
    expect(chatServerView(serverState(), PIN)).toMatchObject({
      choice: "builtIn", line: null, warnings: [], connectForm: false, checkAgain: false, disconnect: false,
    });
  });

  it("asks for a restart when built-in is chosen but this launch is attached", () => {
    expect(chatServerView(serverState({ launchMode: "attached" }), PIN).line)
      .toEqual({ text: "Restart Ticketry to go back to the built-in server.", tone: "warning" });
  });

  it("offers the connect form when My T3 Code is chosen and nothing is connected", () => {
    expect(chatServerView(serverState({ savedMode: "attached" }), PIN))
      .toMatchObject({ choice: "attached", line: null, connectForm: true, disconnect: false });
  });

  it("says a saved connection starts at the next restart", () => {
    const view = chatServerView(serverState({ savedMode: "attached", connection: connectionFor("0.1.14") }), PIN);
    expect(view).toMatchObject({
      line: { text: "Connected to T3 Code 0.1.14. Restart Ticketry to start using it.", tone: "success" },
      warnings: [], connectForm: false, disconnect: true,
    });
  });

  it("says chats run on the person's T3 Code once in use, and warns about another version", () => {
    const view = chatServerView(
      serverState({ savedMode: "attached", launchMode: "attached", connection: connectionFor("0.1.15") }),
      PIN,
    );
    expect(view.line).toEqual({ text: "Chats run on your T3 Code server (T3 Code 0.1.15).", tone: "success" });
    expect(view.warnings).toEqual(["Ticketry was tested with T3 Code 0.1.14."]);
  });

  it("asks for a new link with under seven days of sign-in left", () => {
    const view = chatServerView(
      serverState({ savedMode: "attached", launchMode: "attached", connection: connectionFor(PIN, 3) }),
      PIN,
    );
    expect(view.connectForm).toBe(true);
    expect(view.warnings[0]).toMatch(/^Ticketry's sign-in ends on .+\. Paste a new pairing link before then\.$/);
  });

  it("draws each host problem of an attached launch with its own actions", () => {
    const attached = { savedMode: "attached", launchMode: "attached", connection: connectionFor() } as const;
    expect(chatServerView(serverState({ ...attached, hostStatus: HOST_UNREACHABLE }), PIN)).toMatchObject({
      line: { text: "T3 Code is not running. Open T3 Code; Ticketry reconnects by itself.", tone: "warning" },
      checkAgain: true, connectForm: false, disconnect: true,
    });
    expect(chatServerView(serverState({ ...attached, hostStatus: hostFailed("serverChanged") }), PIN)).toMatchObject({
      line: {
        text: "A different T3 server is answering on this Mac now. Open your T3 Code, or paste a new pairing link.",
        tone: "error",
      },
      checkAgain: true, connectForm: true,
    });
    expect(chatServerView(serverState({ ...attached, hostStatus: hostFailed("signInExpired") }), PIN)).toMatchObject({
      line: { text: "T3 Code no longer accepts Ticketry's sign-in. Paste a new pairing link.", tone: "error" },
      checkAgain: false, connectForm: true,
    });
  });

  it("locks the choice to the launch mode when an environment setting decides it", () => {
    const view = chatServerView(
      serverState({ savedMode: "attached", connection: connectionFor(), overriddenBy: "TICKETRY_T3_EXECUTABLE" }),
      PIN,
    );
    expect(view).toMatchObject({
      choice: "builtIn", overriddenBy: "TICKETRY_T3_EXECUTABLE", line: null, connectForm: false, disconnect: false,
    });
  });

  it("ignores host health in a built-in launch", () => {
    const view = chatServerView(
      serverState({ savedMode: "attached", connection: connectionFor(), hostStatus: HOST_READY }),
      PIN,
    );
    expect(view.checkAgain).toBe(false);
  });
});

describe("chat server refusal copy", () => {
  it("uses section 8's sentences by code, and the desktop's where it carries numbers", () => {
    expect(refusalSentence({ refused: "notAPairingLink", message: "That is not a T3 Code pairing link." }))
      .toBe("That is not a T3 Code pairing link. It looks like http://…/pair#token=….");
    expect(refusalSentence({ refused: "noPort", message: "x" })).toBe(
      "This link has no port number. In T3 Code, create the link while it is set to this Mac only, then paste it here.",
    );
    expect(refusalSentence({ refused: "linkExpiredOrUsed", message: "x" }))
      .toBe("That link has expired or was already used. Create a new one in T3 Code.");
    expect(refusalSentence({ refused: "notAnswering", message: "x" }))
      .toBe("T3 Code is not answering on this Mac. Open T3 Code, then try again.");
    expect(refusalSentence({
      refused: "protocolDiffers",
      message: "This T3 Code version cannot run Ticketry chats yet (protocol 4, needs 3).",
    })).toBe("This T3 Code version cannot run Ticketry chats yet (protocol 4, needs 3).");
    expect(refusalSentence({ refused: "missingScopes", message: "The link is missing permissions: access:write." }))
      .toBe("The link is missing permissions: access:write. Create a new link with all permissions on.");
    expect(refusalSentence({ refused: "notT3", message: "The server at that link did not answer as T3 Code." }))
      .toBe("The server at that link did not answer as T3 Code.");
    expect(refusalSentence({ refused: "unsupported" })).toBe(SERVER_COPY.commandFailed);
  });

  it("names live chats first, then ended chats still being tidied", () => {
    expect(blockingSentence({ liveRuns: 2, pendingCleanups: 1 })).toBe("End your 2 live chats first.");
    expect(blockingSentence({ liveRuns: 0, pendingCleanups: 3 }))
      .toBe("Ticketry is still tidying up 3 ended chats on this server. Try again in a minute.");
    expect(refusalSentence({ refused: "workBlocks", message: "Rust sentence.", blocking: { liveRuns: 0, pendingCleanups: 0 } }))
      .toBe("Rust sentence.");
  });
});
