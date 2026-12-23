import { notify } from "@misty/ui";
import { withMuted, type SpaceNotices } from "@misty/work/spaces/message_notices";
import { createDeviceSetting } from "@/shared/lib/device_setting";

export { chatMuteId, noticesMuted } from "@misty/work/spaces/message_notices";

export interface MessageNoticePrefs {
  spaces: SpaceNotices;
  sound: boolean;
  badge: boolean;
  muted: string[];
}

export const useMessageNotices = createDeviceSetting<MessageNoticePrefs>({
  scope: "message-notices",
  defaults: { spaces: "mentions", sound: true, badge: true, muted: [] },
  normalize: (stored) => {
    const value = (
      stored && typeof stored === "object" ? stored : {}
    ) as Partial<MessageNoticePrefs>;
    return {
      spaces: value.spaces === "all" || value.spaces === "off" ? value.spaces : "mentions",
      sound: value.sound !== false,
      badge: value.badge !== false,
      muted: Array.isArray(value.muted) ? value.muted.filter((id) => typeof id === "string") : [],
    };
  },
});

export function setMuted(spaceId: string, muted: boolean): void {
  useMessageNotices.getState().set((current) => ({
    ...current,
    muted: withMuted(current.muted, spaceId, muted),
  }));
}

export function setMutedWithNotice(muteId: string, muted: boolean, what: string): void {
  setMuted(muteId, muted);
  notify({
    id: `mute-${muteId}`,
    message: `Notifications ${muted ? "off" : "on"} for ${what}`,
    action: { label: "Undo", onSelect: () => setMuted(muteId, !muted) },
  });
}

export function useMuted(spaceId: string, muteId: string, what: string) {
  const space = useMessageNotices((state) => state.value.muted.includes(spaceId));
  const own = useMessageNotices((state) => state.value.muted.includes(muteId));
  const bySpace = space && muteId !== spaceId;
  return {
    muted: space || own,
    bySpace,
    toggle: () => setMutedWithNotice(muteId, !own, what),
  };
}
