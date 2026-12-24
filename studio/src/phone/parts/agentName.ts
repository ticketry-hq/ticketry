export function agentName(agent: string): string {
  return agent ? agent[0].toUpperCase() + agent.slice(1) : "Agent";
}
