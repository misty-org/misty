import { globalPagePath } from "@/desktop/shell/DesktopLayout/navbar/shell_modes";

const validId = /^[\w-]{1,120}$/;

export interface SharedRoute {
  spaceId: string;
  workspaceId: string;
  chatId?: string;
}

export function sharedWorkspacePath(spaceId: string, workspaceId: string, chatId?: string) {
  const query = new URLSearchParams({ space: spaceId, shared: workspaceId });
  if (chatId) query.set("chat", chatId);
  return `${globalPagePath("workbench")}?${query}`;
}

/** The shared workspace a Work page shows, if it shows one. */
export function sharedRouteOf(route: string | undefined): SharedRoute | undefined {
  const [path, rest] = route?.split("?") ?? [];
  if (path !== globalPagePath("workbench") || !rest) return undefined;
  const query = new URLSearchParams(rest.split("#")[0]);
  const spaceId = query.get("space") ?? "";
  const workspaceId = query.get("shared") ?? "";
  const chatId = query.get("chat") ?? "";
  if (!validId.test(spaceId) || !validId.test(workspaceId)) return undefined;
  return { spaceId, workspaceId, chatId: validId.test(chatId) ? chatId : undefined };
}
