import { createElement, isValidElement, type ReactNode } from "react";
import { Hash, User, Users } from "lucide-react";
import { BotIcon } from "@misty-ui/desktop";
import { pageOfRoute, paneViewLabel, type WorkspaceView } from "@/features/app-windows";
import { useAuth } from "@/features/account";
import { useBotsStore } from "@/features/sessions";
import { conversationName, isPrivateAudience, useSpaceConversationList } from "@/features/spaces";
import { botsPlace } from "@/desktop/shell/DesktopLayout/bots/botChats";
import {
  buildThreadRouteId,
  useBuildThreads,
} from "@/desktop/shell/DesktopLayout/build-page/buildThreads";
import { engineIcon } from "@/desktop/shell/DesktopLayout/build-page/workspaces/WorkspaceEngineIcon";
import { hubParts, hubPlace } from "@/desktop/shell/DesktopLayout/hub/hubParts";
import { WorkspaceTabIcon } from "./WorkspaceTabIcon";

const conversationOf = (route: string) =>
  new URLSearchParams(route.split("#")[0]!.split("?")[1] ?? "").get("conversation");

/** What each tab is called and wears: the same as its row in the sidebar. */
export function useTabFaces(scope: string, spaceId: string) {
  const threads = useBuildThreads(scope);
  const botsById = useBotsStore((state) => state.botsById);
  const conversations = useSpaceConversationList(spaceId).data;
  const me = useAuth().user?.id;
  return (view: WorkspaceView): { label: string; icon: ReactNode } => {
    const plain = { label: paneViewLabel(view), icon: <WorkspaceTabIcon view={view} /> };
    if (view.placeholder) return plain;
    const page = pageOfRoute(view.route);
    if (page === "work") {
      const id = buildThreadRouteId(view.route);
      const thread = id ? threads.find((item) => item.id === id) : undefined;
      return thread ? { label: thread.title, icon: engineIcon(thread.engine) } : plain;
    }
    if (page === "hub") {
      const { part } = hubPlace(view.route);
      const shown = hubParts.find((item) => item.value === part);
      if (!shown?.icon) return plain;
      return {
        label: shown.label,
        icon: isValidElement(shown.icon) ? shown.icon : createElement(shown.icon),
      };
    }
    if (page === "bots") {
      const id = botsPlace(view.route).bot;
      const bot = id ? botsById[id] : undefined;
      if (!bot) return plain;
      return {
        label: bot.name,
        icon: <BotIcon seed={bot.botId} variant={bot.avatar || undefined} className="size-4" />,
      };
    }
    if (page === "chats") {
      const id = conversationOf(view.route);
      const conversation = conversations?.find((item) => item.id === id);
      if (!conversation || conversation.kind === "voice") return plain;
      const Icon =
        conversation.audience === "group" ? Users : isPrivateAudience(conversation) ? User : Hash;
      return { label: conversationName(conversation, me), icon: <Icon aria-hidden="true" /> };
    }
    return plain;
  };
}
