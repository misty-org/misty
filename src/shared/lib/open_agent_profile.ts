export const openAgentProfileEvent = "misty:open-agent-profile";

export function requestAgentProfile(agentId: string): void {
  window.dispatchEvent(
    new CustomEvent<{ agentId: string }>(openAgentProfileEvent, { detail: { agentId } }),
  );
}
