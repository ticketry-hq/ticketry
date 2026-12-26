import { findChoice, missingModelTitle, modelTitle, type StartMac } from "./startModel";
import type { StartPlan } from "./startPlan";

/** What a Mac's row says about the chosen model before it is chosen. */
export function macModelNote(
  mac: StartMac, plan: Pick<StartPlan, "wanted" | "found">, macs: readonly StartMac[],
): { readonly text: string; readonly warns: boolean } | null {
  if (mac.blocked) return { text: mac.blocked.reason, warns: !mac.blocked.waiting };
  if (mac.models === "loading") return { text: "Checking its models…", warns: false };
  if (mac.models !== "known" || !plan.wanted) return null;
  const found = findChoice(mac.accounts, plan.wanted);
  return found
    ? { text: `Has ${modelTitle(found)}`, warns: false }
    : { text: `Doesn’t have ${plan.found ? modelTitle(plan.found) : missingModelTitle(plan.wanted, macs)}`, warns: true };
}
