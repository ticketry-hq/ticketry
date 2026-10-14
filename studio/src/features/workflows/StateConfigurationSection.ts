import type { IssueType, ScopedWorkflowSettings, State } from "../../shared/api/types";

/** State identity and authoritative workflow shared by independently owned sections. */
export interface StateConfigurationSectionProps {
  issueType: IssueType;
  state: State;
  workflow: ScopedWorkflowSettings;
}
