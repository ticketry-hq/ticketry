/** An invented board for a made-up recipe app, in Ticketry's own states. No name here is a real ticket's. */
import type {
  PhoneBoard,
  PhoneConversation,
  PhoneModule,
  PhoneRun,
  PhoneState,
  PhoneTicket,
} from "../data/phoneData";

export const DEMO_STATES: readonly PhoneState[] = [
  { id: "ideas", name: "Ideas", group: "backlog", color: "#60646C" },
  { id: "spec", name: "Spec", group: "unstarted", color: "#8E4EC6" },
  { id: "tickets", name: "Tickets", group: "unstarted", color: "#33B1FF" },
  { id: "implement", name: "Implement", group: "started", color: "#F59E0B" },
  { id: "review", name: "Review", group: "started", color: "#08BDBA" },
  { id: "done", name: "Done", group: "completed", color: "#46A758" },
  { id: "cancelled", name: "Cancelled", group: "cancelled", color: "#9AA4BC" },
];

/** States whose arrival starts an agent on the demo Mac. */
export const AUTO_START = new Set(["implement", "review"]);
/** Where the agent already on a ticket goes on with the next step. */
export const HANDS_OVER = new Set(["implement>review"]);

export const DEMO_MODULES: readonly PhoneModule[] = [
  { id: "re", name: "Recipes", folderLinked: true },
  { id: "sh", name: "Shopping", folderLinked: true },
  { id: "ti", name: "Timers", folderLinked: false },
  { id: "ph", name: "Photos", folderLinked: true },
];

export interface DemoTicket extends PhoneTicket {
  readonly description: string;
}

interface TicketSeed {
  module: string;
  name: string;
  state: string;
  description: string;
  parent?: number;
  after?: number;
}

const SEEDS: Record<number, TicketSeed> = {
  949: { module: "re", name: "Add a searchable cookbook picker", state: "review", description: "The + button only creates a cookbook. Let it also **reopen closed cookbooks**, with search.\n\n- Creating stays the first item\n- Closed cookbooks come next\n- See [the design](https://example.com) and `CookbookPicker.tsx`" },
  951: { module: "re", name: "Share the steps that reopen a cookbook", state: "implement", parent: 949, description: "Move show-and-select into one shared hook." },
  953: { module: "re", name: "Use the picker from the keyboard", state: "implement", parent: 949, after: 951, description: "Arrow keys move, Enter selects, Escape closes." },
  952: { module: "re", name: "Create a cookbook from the picker", state: "done", parent: 949, description: "Creating is the first item in the picker." },
  716: { module: "re", name: "Suggest a dinner from leftovers", state: "ideas", description: "Name three dishes that use what is still in the fridge." },
  915: { module: "re", name: "Decide how servings are rounded", state: "spec", description: "Write down when half an egg is acceptable." },
  801: { module: "sh", name: "Sort the list by shop aisle", state: "implement", description: "Do it in three small tickets." },
  803: { module: "sh", name: "Read the aisle of each item", state: "implement", parent: 801, description: "Fall back to the last aisle when one is missing." },
  804: { module: "sh", name: "Let people change an aisle", state: "implement", parent: 801, description: "Remember the change for the next list." },
  805: { module: "sh", name: "Remove the old item order", state: "implement", parent: 801, after: 804, description: "Delete it once every list has aisles." },
  806: { module: "sh", name: "Compare two ways to merge shopping lists", state: "review", description: "Merge the same lists both ways and compare." },
  640: { module: "ti", name: "Pick a sound for the last minute", state: "ideas", description: "It has to be heard over a kitchen fan." },
  720: { module: "ph", name: "Check photos load on a slow network", state: "implement", description: "Open the app once and time the first photo." },
  721: { module: "ph", name: "Write the photo tips", state: "implement", description: "Say how to photograph a plate by a window." },
  722: { module: "ph", name: "Try square thumbnails once more", state: "cancelled", description: "Not needed: the wide ones won." },
};

export const demoId = (number: number) => `t-${number}`;
export const demoKey = (number: number) => `TKT-${number}`;

export function demoTickets(): DemoTicket[] {
  return Object.entries(SEEDS).map(([number, seed]) => ({
    id: demoId(Number(number)),
    key: demoKey(Number(number)),
    name: seed.name,
    stateId: seed.state,
    typeId: seed.parent ? "task" : "story",
    moduleId: seed.module,
    parentId: seed.parent ? demoId(seed.parent) : null,
    blockedBy: seed.after ? [demoId(seed.after)] : [],
    description: seed.description,
  }));
}

const VERBS = ["Check", "Rename", "Speed up", "Explain", "Remove", "Test", "Simplify", "Repair"];
const THINGS = ["the import dialog", "stale cache rows", "the release notes", "slow startup", "the sync log", "empty states", "a flaky test", "old settings"];

/** A large board: 25 modules and 1,300 tickets, most of them finished. */
export function manyTickets(): { modules: PhoneModule[]; tickets: DemoTicket[] } {
  const modules = [...DEMO_MODULES];
  while (modules.length < 25) {
    const number = modules.length + 1;
    modules.push({ id: `m-${number}`, name: `Module ${number}`, folderLinked: number % 5 === 0 });
  }
  const tickets = demoTickets();
  for (let number = 1000; tickets.length < 1300; number += 1) {
    // Half of everything sits in the first module, as boards tend to grow.
    const module = number % 2 ? modules[0] : modules[number % modules.length];
    const state = number % 10 < 8 ? "done" : DEMO_STATES[number % 5].id;
    tickets.push({
      id: demoId(number),
      key: demoKey(number),
      name: `${VERBS[number % 8]} ${THINGS[Math.floor(number / 8) % 8]}, part ${number - 999}`,
      stateId: state,
      typeId: "story",
      moduleId: module.id,
      parentId: null,
      blockedBy: [],
      description: "",
    });
  }
  return { modules, tickets };
}

export function demoBoard(
  modules: readonly PhoneModule[],
  tickets: readonly DemoTicket[],
  runs: ReadonlyMap<string, PhoneRun>,
  conversations: readonly PhoneConversation[] = [],
  hiddenModules: readonly PhoneModule[] = [],
): PhoneBoard {
  const childrenOf = new Map<string, PhoneTicket[]>();
  for (const ticket of tickets) {
    if (!ticket.parentId) continue;
    const siblings = childrenOf.get(ticket.parentId);
    if (siblings) siblings.push(ticket);
    else childrenOf.set(ticket.parentId, [ticket]);
  }
  return {
    projectName: "Demo",
    modules,
    allModules: [...modules, ...hiddenModules],
    states: DEMO_STATES,
    tickets,
    ticketById: new Map(tickets.map((ticket) => [ticket.id, ticket])),
    childrenOf,
    stateById: new Map(DEMO_STATES.map((state) => [state.id, state])),
    moduleById: new Map([...modules, ...hiddenModules].map((module) => [module.id, module])),
    runByTicket: runs,
    conversations: [
      ...conversations.filter(({ ended }) => !ended),
      ...conversations.filter(({ ended }) => ended),
    ],
    conversationById: new Map(conversations.map((one) => [one.id, one])),
  };
}
