import { StateEntryAutomationSection } from "./StateEntryAutomationSection";
import { StateLaunchConfigurationSection } from "./StateLaunchConfigurationSection";
import { StateTransitionsSection } from "./StateTransitionsSection";
import type { StateConfigurationSectionProps } from "./StateConfigurationSection";

const sections = [
  { id: "launch", Component: StateLaunchConfigurationSection },
  { id: "transitions", Component: StateTransitionsSection },
  { id: "entry-automation", Component: StateEntryAutomationSection },
];

export function StateConfigurationSections(props: StateConfigurationSectionProps) {
  return sections.map(({ id, Component }) => <Component key={id} {...props} />);
}
