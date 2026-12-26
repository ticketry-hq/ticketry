/** Invented chats, one for every state an agent can be in. */
import type {
  ConversationEntry,
  PersonQuestion,
  PersonRequest,
  RunConversation,
} from "../link/runConversation";

type Line = [kind: ConversationEntry["kind"], text: string, detail?: string];

export function entries(prefix: string, lines: readonly Line[]): ConversationEntry[] {
  return lines.map(([kind, text, detail], at) => ({
    id: `${prefix}-${at}`,
    kind,
    status: kind === "error" ? "failed" : "done",
    text,
    detail: detail ?? null,
    at: null,
  }));
}

const PROMPT = `Work on this ticket until it is ready for review.

Read the ticket, its parent and its sub-tickets first.
Compare the change with main before you write anything.
Keep every file small and named by its purpose.
Run the narrow tests while you work.
Run the full set once at the end.
Do not commit. Leave the changes in the worktree.
Ask when two readings of the ticket would lead to different work.
Finish with a short list of what changed and what you could not check.`;

const REVIEWED: Line[] = [
  ["person", PROMPT],
  ["activity", "Read the ticket and 3 sub-tickets"],
  ["activity", "Compared the change with main"],
  ["activity", "Edited CookbookPicker.tsx", "+84 -12"],
  ["activity", "Edited useReopenCookbook.ts", "+31"],
  ["activity", "Edited CookbookTabs.tsx", "+6 -22"],
  ["activity", "Ran bun run test picker", "14 passed"],
  ["agent", "The picker works with search, focus and Escape, and closed cookbooks reopen.\n\n| File | Change |\n| --- | --- |\n| `CookbookPicker.tsx` | Search and keyboard |\n| `CookbookTabs.tsx` | Uses the shared hook |\n\nOne thing is not settled by the ticket."],
];

const WORKING: Line[] = [
  ["person", PROMPT],
  ["activity", "Read the ticket and its parent"],
  ["agent", "Three places reopen a cookbook: `CookbookTabs.tsx`, `CookbookList.tsx` and `useFirstCookbook.ts`. All three do the same two steps, so I will move them into **one hook**:\n\n```ts\nexport function useReopenCookbook(id: string) {\n  showCookbook(id);\n  selectCookbook(id);\n}\n```"],
  ["activity", "Wrote useReopenCookbook.ts", "+31"],
  ["activity", "Edited CookbookTabs.tsx", "+6 -22"],
  ["activity", "Ran bun run test tabs", "6 passed"],
];

export const question = (over: Partial<PersonQuestion> & Pick<PersonQuestion, "id" | "question">): PersonQuestion => ({
  header: null,
  multiSelect: false,
  options: [],
  ...over,
});

const EMPTY_PICKER = question({
  id: "q-empty",
  header: "Empty picker",
  question: "When every cookbook is already open, what should the picker show?",
  options: [
    { label: "Only “Create new cookbook”", description: "The list is one row tall" },
    { label: "An empty message", description: "“Every cookbook is open”, then the create row" },
    { label: "Nothing: hide the button", description: null },
  ],
});

const SEVERAL: PersonQuestion[] = [
  EMPTY_PICKER,
  question({
    id: "q-order",
    header: "Order",
    question: "How should closed cookbooks be sorted?",
    options: [
      { label: "Most recently closed first", description: null },
      { label: "By name", description: null },
    ],
  }),
  question({
    id: "q-tests",
    header: "Tests",
    question: "Which of these should get a browser test?",
    multiSelect: true,
    options: [
      { label: "Search", description: "Typing narrows the list" },
      { label: "Keyboard", description: "Arrows, Enter and Escape" },
      { label: "Restore", description: "A closed cookbook comes back selected" },
    ],
  }),
];

const ask = (id: string, over: Partial<PersonRequest>): PersonRequest => ({
  id,
  kind: "question",
  answerable: true,
  prompt: "",
  questions: [],
  decisions: [],
  createdAt: null,
  ...over,
});

function chat(prefix: string, lines: readonly Line[], over: Partial<RunConversation> = {}): RunConversation {
  return {
    sequence: 1,
    working: false,
    entries: entries(prefix, lines),
    truncated: false,
    request: null,
    ...over,
  };
}

export const DEMO_CHATS = {
  question: () => chat("ask", REVIEWED, { request: ask("req-question", { questions: [EMPTY_PICKER] }) }),
  questions: () => chat("asks", REVIEWED, { request: ask("req-questions", { questions: SEVERAL }) }),
  closed: () =>
    chat("closed", REVIEWED, {
      request: ask("req-closed", { questions: [EMPTY_PICKER], answerable: false }),
    }),
  permission: () =>
    chat(
      "perm",
      [
        ["person", PROMPT],
        ["activity", "Built the app", "exit 0"],
        ["activity", "Slowed the network down", "400 kbit/s"],
        ["agent", "Next step is to open the app once and time the first photo."],
      ],
      {
        request: ask("req-permission", {
          kind: "permission",
          prompt: "Run a command:\nopen ./dist/Ticketry.app --args --first-run",
          decisions: ["accept", "acceptForSession", "decline"],
        }),
      },
    ),
  failed: () =>
    chat("fail", [
      ["person", "Write the photo tips."],
      ["activity", "Read the ticket"],
      ["activity", "Read TIPS.md"],
      ["error", "Not signed in. Sign in to Codex on your Mac, then start again."],
    ]),
  result: () =>
    chat(
      "result",
      [
        ["activity", "Built both versions"],
        ["activity", "Merged 42 lists"],
        ["agent", "41 of 42 lists match. One differs:\n\n- **Empty list**: the first way answers `[]`, the second answers `null`\n\nI have not changed anything yet."],
      ],
      { truncated: true },
    ),
  working: () => chat("work", WORKING, { working: true }),
};

/** What a demo agent does once it is set going, a step at a time. */
export const DEMO_STEPS: readonly Line[] = [
  ["activity", "Read the ticket"],
  ["activity", "Looked at 6 files"],
  ["agent", "The change is small. I will make it and run the narrow tests."],
  ["activity", "Edited 2 files", "+18 -4"],
  ["activity", "Ran the narrow tests", "9 passed"],
  ["agent", "Done. The tests pass and nothing else changed."],
];
