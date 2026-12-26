import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

import type { DemoMac } from "../../demo/demoMac";
import { button, renderDemoPhone, tap } from "../../demo/renderDemoPhone";
import { setWindowWidth, SIDEWAYS } from "../../demo/windowWidth";
import type { Place } from "../../navigation/navigationStack";
import { openPanel } from "../ticket/testing/openOnIpad";

/** Long enough to close a box, open it again and type in it while the Mac still saves. */
const SLOW = 80;

beforeEach(() => {
  localStorage.clear();
  setWindowWidth(SIDEWAYS);
});
afterEach(() => vi.unstubAllGlobals());

const slowly = (mac: DemoMac) => { Object.assign(mac.pace, { answer: SLOW }); };
const box = (name: string) => screen.getByRole<HTMLInputElement>("textbox", { name });
const write = (name: string, value: string) => fireEvent.change(box(name), { target: { value } });
const ticket = (number: number): Place => ({ screen: "ticket", ticketId: `t-${number}` });
const onMac = (mac: DemoMac, number: number) => mac.read().tickets.find(({ id }) => id === `t-${number}`)!;
const part = (name: string | RegExp) =>
  within(screen.getByRole("navigation", { name: /^Parts of/ })).getByRole("button", { name });

async function open(at: Place, arrange?: (mac: DemoMac) => void) {
  const phone = renderDemoPhone(at, (mac) => {
    slowly(mac);
    arrange?.(mac);
  });
  await screen.findByRole("button", { name: /^Actions for/ });
  return phone;
}

/** Another tab takes the boxes off the screen; coming back draws new ones. */
function lookAway() {
  tap(part(/^Chat/));
  tap(part("Details"));
}

it("a description typed on while it was saved stays, as a change to what was saved", async () => {
  const { mac } = await open(ticket(949));
  tap(within(screen.getByRole("region", { name: "Description" })).getByRole("button", { name: "Edit" }));
  write("Description", "First");
  tap(button("Save"));
  lookAway();
  write("Description", "First and more");
  await screen.findByText("Saved");
  expect(box("Description")).toHaveValue("First and more");
  expect(onMac(mac, 949).description).toBe("First");
  // It goes on from what was saved, so nothing has to be compared.
  expect(screen.queryByText(/It changed on your Mac/)).toBeNull();
  tap(button("Save"));
  await waitFor(() => expect(onMac(mac, 949).description).toBe("First and more"));
  await waitFor(() => expect(screen.queryByRole("textbox", { name: "Description" })).toBeNull());
});

it("an editor opened again on the same words closes when they are saved", async () => {
  await open(ticket(949));
  tap(within(screen.getByRole("region", { name: "Description" })).getByRole("button", { name: "Edit" }));
  write("Description", "First");
  tap(button("Save"));
  lookAway();
  expect(box("Description")).toHaveValue("First");
  await waitFor(() => expect(screen.queryByRole("textbox", { name: "Description" })).toBeNull());
  expect(screen.queryByText(/did not save it/)).toBeNull();
});

it("a document typed on while it was saved is saved next, with nothing to compare", async () => {
  await open({ ...ticket(915), documentId: "doc-notes" } as Place);
  const words = () => screen.findByRole("textbox", { name: "notes/cooks.md" });
  tap(await screen.findByRole("button", { name: "Edit" }));
  fireEvent.change(await words(), { target: { value: "First" } });
  tap(button("Save"));
  tap(part("Details"));
  tap(part("cooks"));
  fireEvent.change(await words(), { target: { value: "First and more" } });
  await screen.findByText("Saved");
  expect(await words()).toHaveValue("First and more");
  tap(button("Save"));
  await screen.findByRole("button", { name: "Edit" });
  expect(screen.getByText("First and more")).toBeVisible();
  expect(screen.queryByText(/changed on your Mac/)).toBeNull();
});

it("a title typed on while it was saved stays in its box", async () => {
  const { mac } = await open(ticket(949));
  tap(button("Edit title"));
  write("Title", "First");
  tap(button("Save"));
  lookAway();
  write("Title", "Second");
  await screen.findByText("Title saved");
  expect(onMac(mac, 949).name).toBe("First");
  expect(box("Title")).toHaveValue("Second");
  expect(screen.queryByText(/On your Mac it is now/)).toBeNull();
});

it("a sub-ticket being named while another is added stays in its box", async () => {
  const { mac } = await open(ticket(803));
  const add = () => openPanel(() => button("Add a sub-ticket"), "New sub-ticket of TKT-803");
  await add();
  write("Name of the sub-ticket", "One");
  tap(button("Add"));
  fireEvent.keyDown(document.body, { key: "Escape" });
  await add();
  write("Name of the sub-ticket", "Two");
  await screen.findByText("Sub-ticket added");
  expect(box("Name of the sub-ticket")).toHaveValue("Two");
  expect(mac.read().tickets.filter(({ parentId }) => parentId === "t-803").map(({ name }) => name)).toEqual(["One"]);
});

it("rules changed on while they were saved stay, and are saved on the new revision", async () => {
  renderDemoPhone({ screen: "home", moduleId: "re" }, slowly);
  const sheet = () => screen.findByRole("dialog", { name: "Rules for Review" });
  const prompt = () => within(screen.getByRole("dialog")).getByLabelText("Prompt");
  tap(await screen.findByRole("button", { name: "Rules for Review" }));
  await sheet();
  fireEvent.change(prompt(), { target: { value: "First" } });
  tap(button("Save rules"));
  fireEvent.keyDown(prompt(), { key: "Escape" });
  tap(button("Rules for Review"));
  await sheet();
  fireEvent.change(prompt(), { target: { value: "Second" } });
  await screen.findByText(/^Rules saved for every/);
  expect(prompt()).toHaveValue("Second");
  tap(button("Save rules"));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
});

it("a refusal that comes late does not let newer rules overwrite what nobody saw", async () => {
  renderDemoPhone({ screen: "home", moduleId: "re" }, (mac) => {
    slowly(mac);
    mac.situation.workflow = "changed";
  });
  const sheet = () => screen.findByRole("dialog", { name: "Rules for Review" });
  const prompt = () => within(screen.getByRole("dialog")).getByLabelText("Prompt");
  tap(await screen.findByRole("button", { name: "Rules for Review" }));
  await sheet();
  fireEvent.change(prompt(), { target: { value: "First" } });
  tap(button("Save rules"));
  fireEvent.keyDown(prompt(), { key: "Escape" });
  tap(button("Rules for Review"));
  await sheet();
  fireEvent.change(prompt(), { target: { value: "Second" } });
  await screen.findByText(/^Rules for Review: .*changed meanwhile/);
  tap(button("Save rules"));
  // The newer change began before theirs, so it is told of them too.
  expect(await screen.findByRole("alert")).toHaveTextContent(/changed meanwhile/);
  expect(prompt()).toHaveValue("Second");
});
