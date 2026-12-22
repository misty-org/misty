// Orca browser-profile-switch-actions.ts, adapted to temporary WebKit stores.
// MIT © 2026 Lovecast Inc. See NOTICE.
import { agentAccountId } from "@/features/agents/personal/agent_account";
import { currentProfile, currentWindowId, spaceWindow } from "@/features/app-windows";
import {
  useAgentBrowser,
  viewOfTab,
  type PrivateTabProfile,
} from "@/features/agents/agent-browser/agent_browser_store";
import type { AgentTab } from "./agent_tab_records";
export const privateScope = (conversation: string) =>
  JSON.stringify([
    agentAccountId(),
    currentProfile().id,
    currentWindowId(),
    spaceWindow().spaceId,
    conversation,
  ]);

export function privatePageEligible(tab: AgentTab, profile: PrivateTabProfile) {
  const found = viewOfTab(tab.scopeId);
  const record = useAgentBrowser.getState().tabs[tab.scopeId];
  return !!(
    found &&
    found.view.status === "done" &&
    !found.view.taskId &&
    found.view.id.startsWith("person-") &&
    tab.scopeId.startsWith("person-") &&
    !tab.taskId &&
    !tab.runId &&
    !tab.busy &&
    tab.byPerson &&
    privateScope(found.chat.conversationId) === profile.scope &&
    record?.privateProfile?.scope === profile.scope &&
    record.privateProfile.id === profile.id
  );
}
