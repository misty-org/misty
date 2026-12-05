export const openManageAgentsEvent = "misty:open-manage-agents";

export function requestManageAgents(): void {
  window.dispatchEvent(new CustomEvent(openManageAgentsEvent));
}
