import type { DemoMac } from "../demoMac";
import type { DemoScenario } from "../demoScenarios";

const inRules = (situation?: string): DemoScenario => ({
  at: { screen: "home", moduleId: "re" },
  arrange: (mac: DemoMac) => {
    mac.situation.workflow = situation;
  },
  press: ["Rules for Review"],
});

export const WORKFLOW_SCENARIOS = {
  rules: inRules(),
  /** Someone on the Mac saves first. */
  "rules-changed": inRules("changed"),
  "rules-refused": inRules("refused"),
  "rules-unused": inRules("unused"),
} satisfies Record<string, DemoScenario>;
