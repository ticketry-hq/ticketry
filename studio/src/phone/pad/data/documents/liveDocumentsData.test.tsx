import { act, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { connectedPhone, type ConnectedPhone } from "../../../data/testing/connectedPhone";
import { MacRefusal } from "../../../data/testing/fakePhoneLink";
import { rawId, sampleId } from "../../../data/testing/sampleProject";
import { PhoneLinkError } from "../../../link/phoneLink";
import type { DocumentsData, PadDocument } from "./documentsData";
import { liveDocumentsData } from "./liveDocumentsData";

const ticket = { id: sampleId("ticket", 1), moduleId: sampleId("module", 1) };
const lost = () => new PhoneLinkError("unreachable", "");

let phone: ConnectedPhone;
let data: DocumentsData;
/** The design folder on the Mac, by path. */
let files: Record<string, string>;
let attachments: { id: string; filename: string; mime_type: string; size: number }[];
let fileAnswers: number | "silence" | null;

const digest = (text: string) => `sha-${text}`;
const documentId = (path: string) => `id-${path}`;
const listFiles = () => ({
  refresh_task_document_registry: Object.entries(files).map(([relPath, text]) => ({
    __typename: "DesignDocuments", id: documentId(relPath), relPath, contentDigest: digest(text),
  })),
});
const reads = () => vi.mocked(fetch).mock.calls.map(([address]) => String(address));

beforeEach(async () => {
  localStorage.clear();
  files = { "SPEC.md": "one" };
  attachments = [];
  fileAnswers = null;
  phone = await connectedPhone();
  phone.mac.answers.RefreshTaskDocumentRegistry = listFiles;
  phone.mac.answers.WorkTrackerAttachments = () => ({
    attachments: {
      __typename: "Connection",
      nodes: attachments.map((one) => ({
        __typename: "Attachment", file: "", issue_id: rawId("ticket", 1), created_at: "2026-08-22T10:00:00Z", ...one,
      })),
    },
  });
  vi.stubGlobal("fetch", vi.fn(async (address: string) => {
    if (fileAnswers === "silence") throw new TypeError("Load failed");
    if (fileAnswers) return new Response(null, { status: fileAnswers });
    const text = files[address.replace(/^fake-mac:\/\/[^/]+\//, "")];
    return text === undefined
      ? new Response(null, { status: 404 })
      : new Response(text, { headers: { etag: digest(text) } });
  }));
  data = liveDocumentsData({ link: phone.mac.link, session: phone.session });
});
afterEach(() => {
  phone.stop();
  vi.unstubAllGlobals();
});

const documentFact = (cursor: number) => act(() => phone.mac.stream.event(cursor, "document.changed", {
  scope: "task", ownerId: ticket.id, documentId: "x", relPath: "x", changeKind: "modified",
}));

async function openList() {
  const view = renderHook(() => data.useDocuments(ticket));
  await waitFor(() => expect(view.result.current.status).toBe("ready"));
  const list = () => (view.result.current.status === "ready" ? view.result.current.value : []);
  return { ...view, list, labels: () => list().map(({ label }) => label) };
}

async function openSpec() {
  const { list, labels } = await openList();
  const view = renderHook(() => data.useText(list()[0]!));
  await waitFor(() => expect(view.result.current.status).toBe("ready"));
  const text = () => (view.result.current.status === "ready" ? view.result.current.value.text : null);
  return { file: list()[0]!, text, labels };
}

describe("a ticket's documents", () => {
  it("are read once for all who show them, and follow the folder by themselves", async () => {
    const { list, labels } = await openList();
    renderHook(() => data.useDocuments(ticket));
    expect(list()).toMatchObject([{
      kind: "markdown", path: "SPEC.md", version: "sha-one", address: "fake-mac://id-SPEC.md/SPEC.md",
    }]);
    expect(phone.mac.count("RefreshTaskDocumentRegistry")).toBe(1);

    files["notes/design.html"] = "<p>";
    documentFact(2);
    await waitFor(() => expect(labels()).toEqual(["SPEC", "design"]));
    delete files["SPEC.md"];
    documentFact(3);
    await waitFor(() => expect(labels()).toEqual(["design"]));
  });

  it("say why they are missing, and stay once they were read", async () => {
    phone.mac.answers.RefreshTaskDocumentRegistry = () => { throw lost(); };
    const { result } = renderHook(() => data.useDocuments(ticket));
    await waitFor(() => expect(result.current).toEqual({ status: "failed", message: "Your Mac did not answer." }));

    phone.mac.answers.RefreshTaskDocumentRegistry = listFiles;
    act(() => phone.session.retry());
    await waitFor(() => expect(result.current.status).toBe("ready"));
    phone.mac.failure = lost();
    documentFact(2);
    await waitFor(() => expect(phone.mac.count("RefreshTaskDocumentRegistry")).toBeGreaterThan(2));
    expect(result.current).toMatchObject({ status: "ready", value: [{ path: "SPEC.md" }] });
  });
});

describe("a file's text", () => {
  it("is read again only when the file changed, and is there at once on the way back", async () => {
    const { file, text } = await openSpec();
    expect(text()).toBe("one");
    renderHook(() => data.useText(file));
    expect(reads()).toHaveLength(1);

    files["SPEC.md"] = "two";
    renderHook(() => data.useDocuments(ticket));
    documentFact(2);
    await waitFor(async () => expect((await openSpec()).text()).toBe("two"));
    expect(reads()).toHaveLength(2);
  });

  it.each([
    ["silence", "Your Mac did not answer."],
    [504, "Your Mac did not answer."],
    [404, "It is no longer on your Mac."],
  ] as const)("says why it is missing after %s, and comes with Try again", async (answer, message) => {
    const { list } = await openList();
    fileAnswers = answer;
    const { result } = renderHook(() => data.useText(list()[0]!));
    await waitFor(() => expect(result.current).toEqual({ status: "failed", message }));
    fileAnswers = null;
    act(() => phone.session.retry());
    await waitFor(() => expect(result.current).toMatchObject({ status: "ready", value: { text: "one" } }));
  });
});

describe("saving a Markdown file", () => {
  /** As the Mac does: it writes only over the version it was given. */
  const macSaves = () => ({ expectedDigest, content }: Record<string, unknown>) => {
    const now = digest(files["SPEC.md"]!);
    const saved = expectedDigest === now;
    if (saved) files["SPEC.md"] = String(content);
    return {
      save_design_document: { __typename: "Save", saved, stale: !saved, digest: digest(files["SPEC.md"]!) },
    };
  };
  const save = (file: PadDocument, text: string, version = "sha-one") => data.saveDocument({ file, text, version });
  const operations = () => phone.mac.calls
    .filter(({ name }) => name === "SaveDesignDocument").map(({ variables }) => variables.operationId);

  it("writes over the version it started from, and shows the new words without reading them back", async () => {
    phone.mac.answers.SaveDesignDocument = macSaves();
    const { file, text } = await openSpec();
    // Words typed while it was being saved go on from this version.
    await act(async () => expect(await save(file, "mine")).toEqual({ ok: true, version: digest("mine") }));
    expect(files["SPEC.md"]).toBe("mine");
    expect(text()).toBe("mine");
    expect(reads()).toHaveLength(1);
  });

  it("hands back the Mac's words when they changed meanwhile, and then saves over those", async () => {
    phone.mac.answers.SaveDesignDocument = macSaves();
    const { file, text } = await openSpec();
    files["SPEC.md"] = "theirs";
    await act(async () => expect(await save(file, "mine"))
      .toEqual({ ok: false, changed: { text: "theirs", version: "sha-theirs" } }));
    // Taking the Mac's words has to show them.
    expect(text()).toBe("theirs");
    expect(files["SPEC.md"]).toBe("theirs");
    await act(async () => expect(await save(file, "mine", "sha-theirs")).toMatchObject({ ok: true }));
    expect(files["SPEC.md"]).toBe("mine");
  });

  it("looks at the file when the answer is lost, and tries again as the same save", async () => {
    const { file } = await openSpec();
    phone.mac.answers.SaveDesignDocument = () => { throw lost(); };
    await expect(save(file, "mine")).resolves.toMatchObject({
      ok: false, message: expect.stringContaining("Your words are kept here"),
    });
    // This time it was written, and only the answer went missing.
    phone.mac.answers.SaveDesignDocument = (variables) => { macSaves()(variables); throw lost(); };
    await act(async () => expect(await save(file, "mine")).toMatchObject({ ok: true }));
    const [first, second] = operations();
    expect(second).toBe(first);
  });

  it("says when the Mac would not write it", async () => {
    const { file } = await openSpec();
    phone.mac.answers.SaveDesignDocument = () => { throw new MacRefusal("document_save_write_failed"); };
    await expect(save(file, "mine")).resolves.toEqual({
      ok: false, message: "Your Mac could not write the file. Your words are kept here.",
    });
  });
});

describe("attachments", () => {
  it("are listed with where they open from, and leave the list once removed", async () => {
    attachments = [{ id: rawId("ticket", 7), filename: "dot.svg", mime_type: "image/svg+xml", size: 12 }];
    phone.mac.answers.DeleteWorkTrackerAttachment = () => {
      attachments = [];
      return { delete_attachment: true };
    };
    const { result } = renderHook(() => data.useAttachments(ticket.id));
    const id = sampleId("ticket", 7);
    await waitFor(() => expect(result.current).toEqual({
      status: "ready",
      value: [{ id, version: null, address: `fake-mac://attachments/${id}`, name: "dot.svg", size: 12, opens: "image" }],
    }));
    await act(async () => {
      expect(await data.removeAttachment({ ticketId: ticket.id, attachmentId: id })).toMatchObject({ ok: true });
    });
    await waitFor(() => expect(result.current).toEqual({ status: "ready", value: [] }));
  });

  it("follow what is attached on the Mac", async () => {
    const { result } = renderHook(() => data.useAttachments(ticket.id));
    await waitFor(() => expect(result.current.status).toBe("ready"));
    attachments = [{ id: rawId("ticket", 8), filename: "a.txt", mime_type: "text/plain", size: 1 }];
    act(() => phone.mac.stream.event(2, "attachments.changed", {}, rawId("ticket", 1)));
    await waitFor(() => expect(result.current).toMatchObject({ value: [{ name: "a.txt" }] }));
  });
});
