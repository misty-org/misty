// Orca browser-profile-switch-actions.ts, adapted to temporary WebKit stores.
// MIT © 2026 Lovecast Inc. See NOTICE.
import { invoke } from "@tauri-apps/api/core";
import { agentAccountId } from "@/features/agents/personal/agent_account";
import { currentProfile, currentWindowId, spaceWindow } from "@/features/app-windows";
import {
  useAgentBrowser,
  viewOfTab,
  type PrivateTabProfile,
} from "@/features/agents/agent-browser/agent_browser_store";
import type { AgentTab } from "./agent_tab_records";

export type PrivateProfileRow = Pick<PrivateTabProfile, "id" | "name">;
export type ProfileAction =
  { kind: "list" } | { kind: "create"; name: string } | { kind: "remove"; id: string };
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

export function privateInUse(scope: string, id: string) {
  return Object.values(useAgentBrowser.getState().tabs).some(
    (tab) => tab.privateProfile?.scope === scope && tab.privateProfile.id === id,
  );
}

export async function privateProfiles(
  scope: string,
  action: ProfileAction,
  current: () => boolean,
) {
  if (!current() || (action.kind === "remove" && privateInUse(scope, action.id)))
    throw Error("Unavailable");
  const rows = await invoke<PrivateProfileRow[]>("browser_private_profiles", { scope, action });
  if (
    !current() ||
    !Array.isArray(rows) ||
    rows.length > 12 ||
    rows.some(
      (row) =>
        !row ||
        typeof row.name !== "string" ||
        !row.name.trim() ||
        row.name.length > 96 ||
        typeof row.id !== "string" ||
        !/^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/.test(row.id),
    ) ||
    new Set(rows.map((row) => row.id)).size !== rows.length
  )
    throw Error("Unavailable");
  return rows;
}
