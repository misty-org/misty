import type { ConversationTurn } from "./saved_turns";

export interface DeviceSwitchNoticeInfo {
  markerText?: string;
  offlineBranchDevice?: string;
}

/**
 * Inspects consecutive turns to detect when an ordinary chat moved across devices or diverged
 * offline between two devices.
 */
export function detectChatDeviceMarkers(
  turns: readonly ConversationTurn[],
  deviceNameOf: (deviceId: string) => string,
): DeviceSwitchNoticeInfo {
  if (turns.length < 2) return {};
  const previous = turns[turns.length - 2]!;
  const latest = turns[turns.length - 1]!;
  const prevDev = previous.run.device_id?.trim() || "";
  const latestDev = latest.run.device_id?.trim() || "";
  if (!prevDev || !latestDev || prevDev === latestDev) return {};

  const prevStart = Date.parse(previous.run.created_at ?? "") || 0;
  const latestStart = Date.parse(latest.run.created_at ?? "") || 0;
  const prevEnd = Date.parse(previous.events.at(-1)?.timestamp ?? "") || prevStart;

  const latestLabel = deviceNameOf(latestDev);
  // Overlapping timestamps from two distinct devices indicate an offline-diverged branch.
  if (prevEnd > 0 && latestStart > 0 && latestStart < prevEnd) {
    return { offlineBranchDevice: latestLabel };
  }
  return {
    markerText: `Now on ${latestLabel}. Recent messages came along.`,
  };
}
