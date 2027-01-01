import { createDeviceSettingMap } from "@shared/lib/deviceSettingMap";
import type { ChatsViewMode } from "@features/spaces/sidebar";
import { useNavigationOwner } from "@app/shell/shellModes";
export type { ChatsViewMode };

// The scope is older than one Space per window, when each page kept a Space of its own here.
const socialView = createDeviceSettingMap<ChatsViewMode>({
  scope: "shell.page-space-context.v1",
  normalize: normalizeSocialView,
});

export function normalizeSocialView(raw: unknown): ChatsViewMode | undefined {
  const kept = raw && typeof raw === "object" ? (raw as { chatsView?: unknown }).chatsView : raw;
  return kept === "dms" || kept === "channels" ? kept : undefined;
}

/** Whether Social shows channels or direct messages, kept for each Space of a window. */
export function useSocialView(spaceId: string | null) {
  const { account, profile, windowId } = useNavigationOwner();
  const key = account ? JSON.stringify([account, profile, windowId, spaceId]) : undefined;
  return {
    view: socialView.useEntry(key) ?? ("channels" as ChatsViewMode),
    key,
  };
}

export function setSocialView(key: string | undefined, view: ChatsViewMode) {
  if (key && socialView.get(key) !== view) socialView.set(key, view);
}
