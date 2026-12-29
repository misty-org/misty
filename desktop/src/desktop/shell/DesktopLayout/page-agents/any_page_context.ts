import { readOpenWebPage, useOpenWebPage } from "@/features/browser";
import { readOpenFilesPlace, useOpenFilesPlace } from "@/features/file-manager/open_place";
import { useBotsStore } from "@/features/sessions";
import { isPrivateAudience, useSpaceConversationList, type Space } from "@/features/spaces";
import type { OpenPage } from "@misty/work/runs/open_page";
import { engineName } from "@misty/work/engines/engine_names";
import {
  buildThreadRouteId,
  useBuildThreads,
} from "@/desktop/shell/DesktopLayout/workbench/build_threads";
import { useRepositoryRegistry } from "@/desktop/shell/DesktopLayout/workbench/repository_registry";
import type { RailSection } from "@/desktop/shell/DesktopLayout/use_shell_navigation";
import { useGlobalPageAgent } from "./global_page_agent_store";

const SECTION_LABELS: Record<string, string> = {
  work: "Build",
  bots: "Bots",
  automations: "Automations",
  browser: "Browser",
  files: "Files",
  calendar: "Calendar",
  tasks: "Tasks",
  chats: "Social",
  library: "Library",
  hub: "Hub",
  skills: "Hub",
  memory: "Memory",
};

const HUB_PART_LABELS: Record<string, string> = {
  agents: "Agents",
  skills: "Skills",
  mcp: "MCP",
  devices: "Computers",
  servers: "Servers",
};

export interface PageContextInput {
  section: RailSection;
  route: string;
  viewTitle?: string;
  scope: string;
  space?: Space;
}

function queryParam(route: string, key: string): string | null {
  const query = route.split("?")[1]?.split("#")[0];
  if (!query) return null;
  return new URLSearchParams(query).get(key);
}

function sectionDisplayName(section: string): string {
  return SECTION_LABELS[section] ?? "Misty";
}

function hubSummary(route: string): string | undefined {
  const part = queryParam(route, "part") ?? queryParam(route, "tab");
  if (!part) return undefined;
  return HUB_PART_LABELS[part] ?? part;
}

/** Live short summary of whatever page in Misty is currently open. */
export function useAnyPageLabel({
  section,
  route,
  viewTitle,
  scope,
  space,
}: PageContextInput): string {
  const webLabel = useOpenWebPage();
  const filesLabel = useOpenFilesPlace();
  const threads = useBuildThreads(scope);
  const repos = useRepositoryRegistry(scope);
  const botsById = useBotsStore((state) => state.botsById);
  const conversations = useSpaceConversationList(space?.id ?? "").data;

  if (section === "browser") return `Browser — ${webLabel}`;
  if (section === "files") return `Files — ${filesLabel}`;

  if (section === "work") {
    const threadId = buildThreadRouteId(route);
    const thread = threadId ? threads.find((item) => item.id === threadId) : undefined;
    if (thread) {
      const folder = repos.find((repo) => repo.id === thread.folderId)?.name;
      const parts = [folder, thread.title].filter(Boolean);
      return parts.length ? `Build — ${parts.join(" · ")}` : "Build";
    }
    return "Build";
  }

  if (section === "bots") {
    const botId = queryParam(route, "bot");
    const bot = botId ? botsById[botId] : undefined;
    return bot ? `Bots — ${bot.name}` : "Bots";
  }

  if (section === "chats") {
    const path = route.split(/[?#]/)[0] ?? "";
    const convId = queryParam(route, "conversation");
    const conv = conversations?.find((item) => item.id === convId);
    const isDm = path === "/chats" || path.startsWith("/chats/") || (conv && isPrivateAudience(conv));
    if (isDm) return "Social — Private conversation (not shared)";
    if (conv?.title) return `Social — #${conv.title}`;
    return space?.name ? `Social — ${space.name}` : "Social";
  }

  if (section === "hub") {
    const part = hubSummary(route);
    return part ? `Hub — ${part}` : "Hub";
  }

  const pageName = sectionDisplayName(section);
  const detail =
    viewTitle && viewTitle.toLowerCase() !== pageName.toLowerCase()
      ? viewTitle
      : space?.name;
  return detail ? `${pageName} — ${detail}` : pageName;
}

/** Captures structured OpenPage reference context for whichever Misty page is currently active. */
export async function readAnyPageContext({
  section,
  route,
  viewTitle,
  scope,
  space,
}: PageContextInput): Promise<OpenPage | undefined> {
  if (useGlobalPageAgent.getState().kept) return undefined;

  if (section === "browser") return readOpenWebPage();
  if (section === "files") return readOpenFilesPlace();

  const pageName = sectionDisplayName(section);
  const facts: OpenPage["facts"] = [{ label: "Page", value: pageName }];

  if (section === "work") {
    const threadId = buildThreadRouteId(route);
    if (threadId) facts.push({ label: "Thread ID", value: threadId });
    if (viewTitle && viewTitle !== pageName) facts.push({ label: "Open thread", value: viewTitle });
    facts.push({ label: "Route", value: route || "/work" });
    return { name: pageName, facts };
  }

  if (section === "bots") {
    const botId = queryParam(route, "bot");
    const bot = botId ? useBotsStore.getState().botsById[botId] : undefined;
    if (bot) {
      facts.push({ label: "Bot", value: bot.name });
      facts.push({ label: "Engine", value: engineName(bot.provider) });
      if (bot.deviceName) facts.push({ label: "Computer", value: bot.deviceName });
      if (bot.card.job) facts.push({ label: "Job", value: bot.card.job });
    }
    facts.push({ label: "Route", value: route || "/bots" });
    return { name: pageName, facts };
  }

  if (section === "chats") {
    const path = route.split(/[?#]/)[0] ?? "";
    const isDm = path === "/chats" || path.startsWith("/chats/");
    if (isDm) {
      return {
        name: pageName,
        facts: [
          { label: "Page", value: "Social" },
          {
            label: "Conversation",
            value: "A private conversation. Details are not shared with agents.",
          },
        ],
      };
    }
    if (space?.name) facts.push({ label: "Space", value: space.name });
    if (viewTitle && viewTitle !== pageName) facts.push({ label: "Channel", value: viewTitle });
    return { name: pageName, facts };
  }

  if (section === "hub") {
    const part = hubSummary(route);
    if (part) facts.push({ label: "Section", value: part });
    const at = queryParam(route, "at");
    if (at) facts.push({ label: "Focus", value: at });
    facts.push({ label: "Route", value: route || "/hub" });
    return { name: "Hub", facts };
  }

  if (space?.name) facts.push({ label: "Space", value: space.name });
  if (viewTitle && viewTitle.toLowerCase() !== pageName.toLowerCase()) {
    facts.push({ label: "View", value: viewTitle });
  }
  if (route) facts.push({ label: "Route", value: route });
  void scope;
  return { name: pageName, facts };
}
