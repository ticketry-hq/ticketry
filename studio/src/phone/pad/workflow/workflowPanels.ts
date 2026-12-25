/** The sheets of this part. Each has `part: "workflow"` and a `name`. */
export interface WorkflowPanel {
  readonly part: "workflow";
  readonly name: "rules";
  readonly stateId: string;
  /** The module whose list it was opened from. */
  readonly moduleId: string;
}
