export function agentName(agent: string): string {
  if (agent === "agy") return "Antigravity";
  return agent ? agent[0].toUpperCase() + agent.slice(1) : "Agent";
}
