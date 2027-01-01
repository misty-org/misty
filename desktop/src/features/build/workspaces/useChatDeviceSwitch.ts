import { useMemo, useState } from "react";
import { useHostsStore, useRemoteDevicesStore } from "@features/account";
import { useCurrentDeviceId } from "@features/account/remoteDevices";
import { detectChatDeviceMarkers } from "@misty/agent-kit/conversation/deviceMarkers";
import type { ConversationTurn } from "@misty/agent-kit/conversation/savedTurns";
import { extractPriorDeviceFiles, isDeviceHostOnline } from "./elsewhere/deviceHandoffFiles";

export function useChatDeviceSwitchState(params: {
  fromAnotherDevice: boolean;
  previousDeviceId: string | null;
  previousDeviceName?: string;
  localDeviceLabel: string;
  runs: readonly ConversationTurn[];
}) {
  const { fromAnotherDevice, previousDeviceId, previousDeviceName, localDeviceLabel, runs } =
    params;
  const currentDeviceId = useCurrentDeviceId();
  const hosts = useHostsStore((state) => state.devices);
  const remoteDevices = useRemoteDevicesStore((state) => state.devices);
  const [dismissedUncommitted, setDismissedUncommitted] = useState(false);

  const files = useMemo(
    () =>
      fromAnotherDevice && previousDeviceId
        ? extractPriorDeviceFiles(runs, previousDeviceId, currentDeviceId)
        : [],
    [currentDeviceId, fromAnotherDevice, previousDeviceId, runs],
  );

  const previousDeviceOnline = useMemo(
    () =>
      previousDeviceId
        ? isDeviceHostOnline(previousDeviceId, currentDeviceId, hosts, remoteDevices)
        : false,
    [currentDeviceId, hosts, previousDeviceId, remoteDevices],
  );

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
      ? `Now on ${localDeviceLabel}. Earlier turns ran on ${previousDeviceName}.`
      : undefined);

  const uncommittedChanges =
    files.length > 0 && previousDeviceName && !dismissedUncommitted
      ? {
          count: files.length,
          deviceName: previousDeviceName,
          files,
          online: previousDeviceOnline,
        }
      : null;

  return {
    markerText,
    offlineBranchDevice: markers.offlineBranchDevice,
    uncommittedChanges,
    dismissUncommitted: () => setDismissedUncommitted(true),
  };
}
