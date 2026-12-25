import { arrangeConversations } from "../demoConversations";
import type { DemoMac } from "../demoMac";
import type { DemoScenario } from "../demoScenarios";
import { DEMO_MODULES, manyTickets } from "../demoTickets";

const inRecipes = { screen: "home", moduleId: "re" } as const;

/** One module whose tab is hidden on the Mac, so the iPad's menu starts with something closed. */
const hideTimers = (mac: DemoMac) => mac.change({
  modules: DEMO_MODULES.filter(({ id }) => id !== "ti"),
  hiddenModules: DEMO_MODULES.filter(({ id }) => id === "ti"),
});

/** The layouts with a left column, for windows from 700 wide. */
export const SHELL_SCENARIOS = {
  now: { at: inRecipes, arrange: arrangeConversations, press: ["Now, 4 waiting for you"] },
  "modules-menu": { at: inRecipes, arrange: hideTimers, press: ["Modules"] },
  "modules-many": {
    at: inRecipes,
    arrange: (mac) => mac.change(manyTickets()),
    press: ["Modules"],
  },
  "modules-none": {
    at: inRecipes,
    press: ["Close Recipes", "Close Shopping", "Close Timers", "Close Photos"],
  },
  "modules-long": {
    at: inRecipes,
    arrange: (mac) => mac.change({
      modules: mac.read().modules.map((one) => ({
        ...one, name: `${one.name}: everything about them in one place, for every week`,
      })),
    }),
  },
  "column-hidden": {
    at: { screen: "ticket", ticketId: "t-949" },
    press: ["Hide the list"],
  },
} satisfies Record<string, DemoScenario>;
