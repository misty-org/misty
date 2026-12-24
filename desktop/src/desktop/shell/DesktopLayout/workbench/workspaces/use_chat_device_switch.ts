import { useEffect, useMemo, useState } from "react";
import { hostGetChanges, useHostsStore } from "@/features/account";
import { detectChatDeviceMarkers } from "@misty/work/conversation/device_markers";
import type { ConversationTurn } from "@misty/work/conversation/saved_turns";

export function useChatDeviceSwitchState(params: {
  fromAnotherDevice: boolean;
  previousDeviceId: string | null;
  previousDeviceName?: string;
  localDeviceLabel: string;
  folder?: string;
  runs: readonly ConversationTurn[];
}) {
  const {
    fromAnotherDevice,
    previousDeviceId,
    previousDeviceName,
    localDeviceLabel,
    folder,
    runs,
  } = params;
  const hosts = useHostsStore((state) => state.devices);
  const [uncommittedCount, setUncommittedCount] = useState(0);
  const [dismissedUncommitted, setDismissedUncommitted] = useState(false);

  useEffect(() => {
    if (!fromAnotherDevice || !previousDeviceId || !folder || dismissedUncommitted) {
      setUncommittedCount(0);
      return;
    }
    let active = true;
    void hostGetChanges(previousDeviceId, folder)
      .then((res) => {
        if (active) setUncommittedCount(res.files.length);
      })
      .catch(() => {
        if (active) setUncommittedCount(0);
      });
    return () => {
      active = false;
    };
  }, [dismissedUncommitted, folder, fromAnotherDevice, previousDeviceId]);

  const markers = useMemo(
    () =>
      detectChatDeviceMarkers(runs, (id) => {
        if (id === "local") return "This computer";
        return hosts.find((d) => d.id === id)?.name || id;
      }),
    [hosts, runs],
  );

  const markerText =
    markers.markerText ??
    (fromAnotherDevice && previousDeviceName
      ? `Now on ${localDeviceLabel}. Recent messages came along.`
      : undefined);

  const uncommittedChanges =
    uncommittedCount > 0 && previousDeviceName && !dismissedUncommitted
      ? { count: uncommittedCount, deviceName: previousDeviceName }
      : null;

  return {
    markerText,
    offlineBranchDevice: markers.offlineBranchDevice,
    uncommittedChanges,
    dismissUncommitted: () => setDismissedUncommitted(true),
  };
}
