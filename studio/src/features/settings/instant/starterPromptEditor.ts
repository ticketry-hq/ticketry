import type { EditorDefinition } from "../../../shared/editorLifecycle";

/** The editable part of the instant launch setting; auto-close has no control. */
export interface StarterPromptDraft {
  initialPrompt: string;
}

export const starterPromptEditor: EditorDefinition<StarterPromptDraft> = {
  fields: [
    {
      key: "initialPrompt",
      kind: "multiline",
      label: "Conversation starter prompt",
      heading: "Starter prompt",
      description: "Add standing instructions for every new conversation.",
      maxCharacters: 8_000,
      counter: true,
      rows: 8,
      placeholder: "For example: keep changes limited to the selected module.",
      monospace: true,
    },
  ],
  equals: (a, b) => a.initialPrompt === b.initialPrompt,
  empty: { initialPrompt: "" },
  saveLabel: "Save conversation settings",
  lockWhileSaving: true,
  messages: {
    saved: "Conversation settings saved.",
    loadFailed: "Conversation settings could not be loaded.",
    saveFailed: "Conversation settings could not be saved.",
  },
};
