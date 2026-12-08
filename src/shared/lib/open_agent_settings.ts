export const openAgentSettingsEvent = "misty:open-agent-settings";

export function requestAgentSettings(agentId: string): void {
  window.dispatchEvent(
    new CustomEvent<{ agentId: string }>(openAgentSettingsEvent, { detail: { agentId } }),
  );
}
