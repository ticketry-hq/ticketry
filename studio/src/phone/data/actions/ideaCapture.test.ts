import { afterEach, beforeEach, describe, expect, it } from "vitest";

import { PhoneLinkError } from "../../link/phoneLink";
import { readBoardRows } from "../board/boardQueries";
import type { PhoneActions } from "../phoneData";
import { connectedPhone, type ConnectedPhone } from "../testing/connectedPhone";
import type { FakeMac } from "../testing/fakePhoneLink";
import { PHONE, rawId, sampleId, sampleTicket, sampleWorkItem, SITE } from "../testing/sampleProject";
import { OUTCOME_UNKNOWN } from "./refusalMessages";

let phone: ConnectedPhone;
let mac: FakeMac;
let actions: PhoneActions;
const unreachable = new PhoneLinkError("unreachable", "");

beforeEach(async () => {
  phone = await connectedPhone();
  ({ mac, actions } = phone);
});

afterEach(() => phone.stop());

describe("saving an idea", () => {
  const idea = {
    moduleId: sampleId("module", PHONE), name: "Say hello", description: "Loudly",
  };
  const saved = sampleTicket(7, { name: "Say hello" });
  /** The Mac saves it; whether the phone hears so is another matter. */
  const saves = (answers: boolean) => () => {
    mac.tickets = [...mac.tickets, saved];
    if (!answers) throw unreachable;
    return { create_work_item: sampleWorkItem(saved, "Loudly") };
  };

  it("creates a Story in the module, listed before it says so", async () => {
    mac.answers.CreateWorkTrackerWorkItem = saves(true);
    expect(await actions.captureIdea(idea)).toEqual({
      ok: true, value: { ticketId: sampleId("ticket", 7) },
    });
    expect(mac.calls.find(({ name }) => name === "CreateWorkTrackerWorkItem")?.variables).toEqual({
      projectId: rawId("project", 1), issueTypeId: rawId("type", 1),
      parentId: rawId("module", PHONE), name: "Say hello", description: "Loudly",
    });
    expect(readBoardRows(sampleId("project", 1))?.tickets.tickets.nodes).toHaveLength(2);
  });

  it("finds the ticket of an answer that was lost, and makes no second one", async () => {
    mac.answers.CreateWorkTrackerWorkItem = saves(false);
    expect(await actions.captureIdea(idea)).toEqual({ ok: false, message: OUTCOME_UNKNOWN });
    expect(await actions.captureIdea(idea)).toEqual({
      ok: true, value: { ticketId: sampleId("ticket", 7) },
    });
    expect(mac.count("CreateWorkTrackerWorkItem")).toBe(1);
  });

  it("creates it on the retry when the first one never arrived", async () => {
    // One of the same name in another module, and an old one here, are not it.
    mac.tickets = [sampleTicket(1), sampleTicket(5, { name: "Say hello" })];
    await phone.session.reloadTickets();
    mac.answers.CreateWorkTrackerWorkItem = () => {
      mac.tickets = [...mac.tickets, sampleTicket(6, { name: "Say hello", module: SITE })];
      throw unreachable;
    };
    await actions.captureIdea(idea);
    mac.answers.CreateWorkTrackerWorkItem = saves(true);
    expect(await actions.captureIdea(idea)).toMatchObject({ ok: true });
    expect(mac.count("CreateWorkTrackerWorkItem")).toBe(2);
  });

  it("sends one idea once when it is saved twice at the same time", async () => {
    mac.answers.CreateWorkTrackerWorkItem = saves(true);
    const [first, second] = await Promise.all([actions.captureIdea(idea), actions.captureIdea({ ...idea })]);
    expect(first).toEqual(second);
    expect(mac.count("CreateWorkTrackerWorkItem")).toBe(1);
  });
});
