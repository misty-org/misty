import { useEffect, useMemo, useState } from "react";
import { hostGetChanges, useHostsStore, useRemoteDevicesStore } from "@features/account";
import { useCurrentDeviceId } from "@features/account/remoteDevices";
import { detectChatDeviceMarkers } from "@misty/agent-kit/conversation/deviceMarkers";
import type { ConversationTurn } from "@misty/agent-kit/conversation/savedTurns";
import {
  extractPriorDeviceFiles,
  isDeviceHostOnline,
  mergeStayedBehindFiles,
  type StayedBehindFile,
} from "./elsewhere/deviceHandoffFiles";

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
  const currentDeviceId = useCurrentDeviceId();
  const hosts = useHostsStore((state) => state.devices);
  const remoteDevices = useRemoteDevicesStore((state) => state.devices);
  const [liveFiles, setLiveFiles] = useState<StayedBehindFile[]>([]);
  const [dismissedUncommitted, setDismissedUncommitted] = useState(false);

  useEffect(() => {
    if (!fromAnotherDevice || !previousDeviceId || !folder || dismissedUncommitted) {
      setLiveFiles([]);
      return;
    }
    let active = true;
    void hostGetChanges(previousDeviceId, folder)
      .then((res) => {
        if (!active) return;
        const files = (res.files ?? [])
          .filter((entry) => typeof entry.path === "string" && entry.path.trim())
          .map((entry) => ({
            path: entry.path.trim(),
            status:
              typeof entry.status === "string" && entry.status.trim() ? entry.status.trim() : "M",
          }));
        setLiveFiles(files);
      })
      .catch(() => {
        if (active) setLiveFiles([]);
      });
    return () => {
      active = false;
    };
  }, [dismissedUncommitted, folder, fromAnotherDevice, previousDeviceId]);

  const snapshotFiles = useMemo(
    () =>
      fromAnotherDevice && previousDeviceId
        ? extractPriorDeviceFiles(runs, previousDeviceId, currentDeviceId)
        : [],
    [currentDeviceId, fromAnotherDevice, previousDeviceId, runs],
  );

  const files = useMemo(
    () => mergeStayedBehindFiles(liveFiles, snapshotFiles),
    [liveFiles, snapshotFiles],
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
    earlierTurnsDevice: fromAnotherDevice ? previousDeviceName : undefined,
    previousDeviceOnline,
    offlineBranchDevice: markers.offlineBranchDevice,
    uncommittedChanges,
    dismissUncommitted: () => setDismissedUncommitted(true),
  };
}
