import type { IssueType, State } from "../../shared/api/types";

export function StateConfigurationIssueTypes({ state, types, selectedTypeId, onSelectType }: {
  state: State;
  types: IssueType[];
  selectedTypeId: string;
  onSelectType: (typeId: string) => void;
}) {
  return (
    <section aria-label={`${state.name} issue type`} className="space-y-3">
      <h2 className="text-base font-semibold text-text-primary">Issue type</h2>
      <div
        role="tablist"
        aria-label="Issue types"
        className="flex flex-wrap gap-2"
      >
        {types.map((type) => (
          <button
            key={type.id}
            type="button"
            role="tab"
            aria-selected={type.id === selectedTypeId}
            onClick={() => onSelectType(type.id)}
            className={type.id === selectedTypeId
              ? "border border-focus-accent bg-pane-title px-3 py-1.5 text-sm font-medium text-text-primary"
              : "border border-pane-border px-3 py-1.5 text-sm text-text-muted hover:border-text-muted hover:text-text-primary"}
          >
            {type.name}
          </button>
        ))}
      </div>
    </section>
  );
}
