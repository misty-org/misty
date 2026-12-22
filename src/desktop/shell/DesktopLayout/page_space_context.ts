import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";
import { useNavigationOwner } from "./shell_modes";

import type { ChatsViewMode } from "@/features/spaces/chat/sidebar/ModeSidebar";
export type { ChatsViewMode };

export type PageSpaceContext = {
  chatsSpaceId: string | null;
  chatsView: ChatsViewMode;
  librarySpaceId: string | null;
  tasksContext: string;
};

export const defaultPageContext: PageSpaceContext = {
  chatsSpaceId: null,
  chatsView: "channels",
  librarySpaceId: null,
  tasksContext: "all",
};

export function pageContextKey(account: string, profile: string, windowId: string): string {
  return JSON.stringify([account, profile, windowId]);
}

function normalizeSpaceId(raw: unknown): string | null {
  return typeof raw === "string" && raw.trim() ? raw.trim() : null;
}

export function normalizePageContext(raw: unknown): PageSpaceContext | undefined {
  if (!raw || typeof raw !== "object") return undefined;
  const candidate = raw as Partial<PageSpaceContext>;
  return {
    chatsSpaceId: normalizeSpaceId(candidate.chatsSpaceId),
    chatsView: candidate.chatsView === "dms" ? "dms" : "channels",
    librarySpaceId: normalizeSpaceId(candidate.librarySpaceId),
    tasksContext:
      typeof candidate.tasksContext === "string" && candidate.tasksContext.trim()
        ? candidate.tasksContext.trim()
        : "all",
  };
}

export const pageSpaceContext = createDeviceSettingMap<PageSpaceContext>({
  scope: "shell.page-space-context.v1",
  normalize: normalizePageContext,
});

export function getPageSpaceContext(key: string): PageSpaceContext {
  return pageSpaceContext.get(key) ?? defaultPageContext;
}

export function updatePageSpaceContext(key: string, patch: Partial<PageSpaceContext>): void {
  const current = getPageSpaceContext(key);
  const next: PageSpaceContext = {
    chatsSpaceId: patch.chatsSpaceId !== undefined ? patch.chatsSpaceId : current.chatsSpaceId,
    chatsView: patch.chatsView !== undefined ? patch.chatsView : current.chatsView,
    librarySpaceId:
      patch.librarySpaceId !== undefined ? patch.librarySpaceId : current.librarySpaceId,
    tasksContext: patch.tasksContext !== undefined ? patch.tasksContext : current.tasksContext,
  };
  if (
    next.chatsSpaceId === current.chatsSpaceId &&
    next.chatsView === current.chatsView &&
    next.librarySpaceId === current.librarySpaceId &&
    next.tasksContext === current.tasksContext
  )
    return;
  pageSpaceContext.set(key, next);
}

export function usePageSpaceContext(): PageSpaceContext {
  const { account, profile, windowId } = useNavigationOwner();
  const key = account ? pageContextKey(account, profile, windowId) : undefined;
  return pageSpaceContext.useEntry(key) ?? defaultPageContext;
}
