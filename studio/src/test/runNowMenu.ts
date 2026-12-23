import { fireEvent, waitFor, within } from "@testing-library/react";
import { expect } from "vitest";

const RUN_NOW = "Run now without planning";

function trigger(scope: HTMLElement): HTMLElement {
  return within(scope).getByRole("button", { name: "Issue actions" });
}

function openMenu(scope: HTMLElement): HTMLElement {
  if (trigger(scope).getAttribute("aria-expanded") !== "true") fireEvent.click(trigger(scope));
  return within(scope).getByRole("menu", { name: "Issue actions" });
}

function closeMenu(scope: HTMLElement): void {
  if (trigger(scope).getAttribute("aria-expanded") === "true") fireEvent.click(trigger(scope));
}

/** Wait until the ticket's ⋯ menu offers Run now, then close the menu. */
export async function findRunNow(scope: HTMLElement): Promise<void> {
  await within(scope).findByRole("button", { name: "Issue actions" });
  await within(openMenu(scope)).findByRole("menuitem", { name: new RegExp(RUN_NOW) });
  closeMenu(scope);
}

/** Choose Run now from the ticket's ⋯ menu. */
export function chooseRunNow(scope: HTMLElement): void {
  fireEvent.click(within(openMenu(scope)).getByRole("menuitem", { name: new RegExp(RUN_NOW) }));
}

/** Wait until the ticket's ⋯ menu does not offer Run now. */
export async function expectNoRunNow(scope: HTMLElement): Promise<void> {
  await waitFor(() =>
    expect(within(openMenu(scope)).queryByRole("menuitem", { name: /^Run/ })).toBeNull(),
  );
  closeMenu(scope);
}

/** The ⋯ menu's held item while a start is pending. */
export function pendingRunNow(scope: HTMLElement): HTMLElement {
  return within(openMenu(scope)).getByRole("menuitem", { name: "Running now…" });
}
