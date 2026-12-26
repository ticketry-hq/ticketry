import { useMemo, useSyncExternalStore } from "react";

import type { DemoMac } from "../../../demo/demoMac";
import { changedRules, RULES_CHANGED, rulesProblem } from "../../data/workflow/changedRules";
import type { RulesSaved, StateRules, WorkflowData } from "../../data/workflow/workflowData";
import { DEMO_AGENTS, demoTypeRules } from "./demoRules";

type AllRules = Readonly<Record<string, Readonly<Record<string, StateRules>>>>;

/** `changed`: someone on the Mac saves first. `refused`: the Mac says no. `unused`: no type uses the state. */
export function demoWorkflowData(mac: DemoMac): WorkflowData {
  let all: AllRules = {
    story: demoTypeRules("story", "Story"),
    task: demoTypeRules("task", "Task"),
  };
  const listeners = new Set<() => void>();
  const subscribe = (listener: () => void) => {
    listeners.add(listener);
    return () => void listeners.delete(listener);
  };
  const write = (typeId: string, stateId: string, next: StateRules) => {
    const type = { ...all[typeId], [stateId]: next };
    // One number counts the changes of a type, whichever state they are in.
    const raised = Object.fromEntries(Object.entries(type).map(([id, rules]) =>
      [id, { ...rules, revision: rules.revision + 1 }]));
    all = { ...all, [typeId]: raised };
    listeners.forEach((listener) => listener());
  };

  return {
    useStateRules(stateId) {
      const now = useSyncExternalStore(subscribe, () => all);
      return useMemo(() => ({
        status: "ready",
        value: {
          types: mac.situation.workflow === "unused" ? [] : Object.values(now).map((type) => type[stateId]!),
          agents: DEMO_AGENTS,
          defaultAgent: "Claude",
        },
      }), [now, stateId]);
    },

    async saveStateRules({ typeId, stateId, revision, change }): Promise<RulesSaved> {
      await new Promise((resolve) => setTimeout(resolve, mac.pace.answer));
      if (mac.situation.workflow === "changed") {
        mac.situation.workflow = undefined;
        write(typeId, stateId, { ...all[typeId]![stateId]!, skills: ["research"] });
      }
      if (mac.situation.workflow === "refused") {
        return { ok: false, message: "Your Mac no longer has this model. Pick another one." };
      }
      const rules = all[typeId]![stateId]!;
      if (rules.revision !== revision) {
        return { ok: false, message: RULES_CHANGED, newRevision: rules.revision };
      }
      const wanted = changedRules(rules, change);
      const problem = rulesProblem(rules, wanted, "Claude");
      if (problem) return { ok: false, message: problem };
      write(typeId, stateId, wanted);
      return { ok: true, revision: all[typeId]![stateId]!.revision };
    },
  };
}
