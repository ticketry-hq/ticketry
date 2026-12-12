import { expect, type APIRequestContext, type Page } from "@playwright/test";
import { LoadResumePointDocument } from "../src/features/settings/generated/resumePoint.documents";
import { graphql } from "./support";

/**
 * The Person's synced Resume point (CDN-3684, "Open where I last was"; spec
 * decision 10 and `ticket-workspace-tabs.md`) is saved 200 ms after the
 * captured place changes: the selected project, module or ticket, or a
 * remembered tab (`resume-point/controller.ts`). The save records whatever
 * place is current when it fires. So a save can land while a
 * read-only interaction is observed: either the one armed by the navigation
 * that set up the case, or one armed by the interaction itself that syncs
 * state already shown (such as the opened ticket's remembered Details tab).
 *
 * Read-only cases therefore leave `UpdateResumePoint` out of their write list.
 * Before the read-only interaction they settle every armed save and keep the
 * stored point as a baseline (`settleResumePoint`); afterwards every point
 * sent, and the point finally stored, must equal that baseline, except that
 * the opened ticket may gain its Details tab. Inspecting, searching or reading
 * a guide must never move where the person is: no selected ticket in any
 * module, and no other ticket's tab, may change.
 */
export const RESUME_POINT_WRITE = "UpdateResumePoint";

export interface SentResumePoint {
  projectId: string;
  moduleId: string | null;
  selectedTicketByModule: Record<string, string>;
  activeTabByTicket: Record<string, { kind: string }>;
}

/**
 * The place a read-only case opened. `ticketId: null` means no ticket is
 * selected in that module; `untouchedModules` must gain no selected ticket.
 */
export interface OpenedPlace {
  projectId: string;
  moduleId: string;
  ticketId: string | null;
  untouchedModules?: readonly string[];
}

export function isResumePointWrite(operationName: string | undefined | null): boolean {
  return operationName === RESUME_POINT_WRITE;
}

/** Collects the value of every Resume point write the page sends from now on. */
export function watchResumePointWrites(page: Page): SentResumePoint[] {
  const sent: SentResumePoint[] = [];
  page.on("request", (request) => {
    if (!request.url().endsWith("/graphql")) return;
    const body = request.postDataJSON() as
      { operationName?: string; variables?: { value?: SentResumePoint } } | null;
    if (isResumePointWrite(body?.operationName) && body?.variables?.value) sent.push(body.variables.value);
  });
  return sent;
}

function expectPlace(point: SentResumePoint, place: OpenedPlace, label: string): void {
  expect(point.projectId, `${label} project`).toBe(place.projectId);
  expect(point.moduleId, `${label} module`).toBe(place.moduleId);
  expect(point.selectedTicketByModule[place.moduleId], `${label} ticket`).toBe(place.ticketId ?? undefined);
  for (const moduleId of place.untouchedModules ?? []) {
    expect(point.selectedTicketByModule[moduleId], `${label} ticket in ${moduleId}`).toBeUndefined();
  }
  // Only the opened ticket's Details tab, which it already shows, may be recorded.
  if (place.ticketId) {
    expect([undefined, "details"], `${label} active tab`)
      .toContain(point.activeTabByTicket[place.ticketId]?.kind);
  }
}

/**
 * Present while a navigation change has not reached the shared Resume point.
 * Must equal `LOCAL_CHOICE_KEY` in `src/features/resume-point/localChoice.ts`:
 * if it drifts, the settle wait below passes at once and the check depends on
 * timing again.
 */
const PENDING_CHOICE_KEY = "studio.resumePoint.localChoice:v1";

/** The Resume point the read-only window starts from, and the first save it may send. */
export interface ResumePointBaseline {
  point: SentResumePoint;
  from: number;
}

async function settled(page: Page): Promise<void> {
  await expect.poll(
    () => page.evaluate((key) => localStorage.getItem(key), PENDING_CHOICE_KEY),
    { message: "every armed Resume point save has settled" },
  ).toBeNull();
}

async function storedPoint(request: APIRequestContext): Promise<SentResumePoint> {
  const stored = (await graphql(request, LoadResumePointDocument, {})).resume_point_setting?.value as
    SentResumePoint | undefined;
  expect(stored, "a stored Resume point").toBeTruthy();
  return stored!;
}

/**
 * Settles every save armed by the navigation that set up the case and returns
 * the stored point as the baseline. It must already record the opened place.
 * Call it just before the read-only interaction.
 */
export async function settleResumePoint(
  page: Page, request: APIRequestContext, sent: readonly SentResumePoint[], place: OpenedPlace,
): Promise<ResumePointBaseline> {
  await settled(page);
  const point = await storedPoint(request);
  expectPlace(point, place, "Baseline Resume point");
  return { point, from: sent.length };
}

function expectUnmoved(point: SentResumePoint, baseline: SentResumePoint, place: OpenedPlace, label: string): void {
  expect(point.selectedTicketByModule, `${label} selected tickets`).toEqual(baseline.selectedTicketByModule);
  const tabs = (tabsByTicket: SentResumePoint["activeTabByTicket"]) =>
    Object.fromEntries(Object.entries(tabsByTicket).filter(([ticket]) => ticket !== place.ticketId));
  expect(tabs(point.activeTabByTicket), `${label} other tickets' tabs`).toEqual(tabs(baseline.activeTabByTicket));
}

/**
 * Waits until every Resume point save the page armed has settled, then checks
 * that each point sent since the baseline, and the point finally stored,
 * records the opened place and otherwise equals the baseline. Waiting first
 * makes the check independent of where the 200 ms delay fell: a save armed by
 * the case's last click is sent and checked too.
 */
export async function expectResumePointKeptPlace(
  page: Page, request: APIRequestContext, sent: readonly SentResumePoint[], place: OpenedPlace,
  baseline: ResumePointBaseline,
): Promise<void> {
  await settled(page);
  // Read the live list only now, so saves sent while settling are checked too.
  for (const point of sent.slice(baseline.from)) {
    expectPlace(point, place, "Sent Resume point");
    expectUnmoved(point, baseline.point, place, "Sent Resume point");
  }
  const stored = await storedPoint(request);
  expectPlace(stored, place, "Stored Resume point");
  expectUnmoved(stored, baseline.point, place, "Stored Resume point");
}
