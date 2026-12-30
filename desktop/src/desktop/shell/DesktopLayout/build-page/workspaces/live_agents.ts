import { botsPath } from "@/desktop/shell/DesktopLayout/bots/bot_chats";
import { useBotsStore } from "@/features/sessions";
import { getWorkspaceCatalog } from "./catalog";
import { workspaceAgentId, workspaceOfAgent } from "./workspace_agent_profile";
import { currentWorkScope } from "./work_draft";
import { workspaceThreadPath } from "./workspace_thread";

const workspaces = () =>
  getWorkspaceCatalog(currentWorkScope()).items.filter((item) => !item.archived);

const bots = () => Object.values(useBotsStore.getState().botsById).filter((bot) => !bot.archived);

export const listLiveAgents = () => [
  ...bots().map((bot) => ({ id: bot.botId, name: bot.name })),
  ...workspaces().map((item) => ({ id: workspaceAgentId(item.id), name: item.name })),
];

export function liveAgentRoute(agentId: string) {
  if (bots().some((bot) => bot.botId === agentId)) return botsPath({ bot: agentId });
  const workspace = workspaceOfAgent(agentId);
  return workspace ? workspaceThreadPath(currentWorkScope(), workspace) : undefined;
}
