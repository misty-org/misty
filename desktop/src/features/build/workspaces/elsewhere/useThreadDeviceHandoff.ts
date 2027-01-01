import { useCallback, useEffect, useMemo } from "react";
import type { ConversationTurn } from "@misty/agent-kit/conversation/savedTurns";
import { detectChatDeviceMarkers } from "@misty/agent-kit/conversation/deviceMarkers";
import { useHostsStore, useRemoteDevicesStore } from "@features/account";
import { useCurrentDeviceId } from "@features/account/remoteDevices";
import { hostLabel } from "@features/agents/remote-projects";
import { useServerConversations } from "@features/agents/sessions";
import {
  continueChatOnDevice,
  deviceHandoffs,
  dismissDeviceHandoffNotice,
  inspectStayedBehindFiles,
  isLocalDeviceId,
  rawDeviceId,
  toExecutionHostId,
} from "./deviceHandoff";
import {
  buildHandoffDismissalKey,
  extractPriorDeviceFiles,
  inferPriorDeviceFromRuns,
  isDeviceHostOnline,
  mergeStayedBehindFiles,
  persistHandoffDismissal,
  useHandoffDismissed,
} from "./deviceHandoffFiles";

/**
 * Reactive state for `ThreadDeviceNotices` (works in both Build threads and workspace sessions).
 * Surfaces which computer earlier turns ran on, cross-computer move markers, offline branch
 * warnings, and the exact uncommitted/edited files that stayed behind on the previous computer.
 */
export function useThreadDeviceHandoff(params: {
  sessionId: string;
  scope: string;
  folder?: string;
  runs: readonly ConversationTurn[];
  localDeviceLabel?: string;
  previousDeviceId?: string | null;
  previousDeviceName?: string;
}) {
  const {
    sessionId,
    scope,
    folder,
    runs,
    localDeviceLabel = "This computer",
    previousDeviceId: explicitPreviousDeviceId,
    previousDeviceName: explicitPreviousDeviceName,
  } = params;
  const handoff = deviceHandoffs.useEntry(sessionId);
  const currentDeviceId = useCurrentDeviceId();
  const hosts = useHostsStore((state) => state.devices);
  const remoteDevices = useRemoteDevicesStore((state) => state.devices);
  const serverRow = useServerConversations((state) => state.byId[sessionId]);

  const nameOf = useCallback(
    (id: string) => {
      if (isLocalDeviceId(id, currentDeviceId)) return localDeviceLabel;
      const plain = rawDeviceId(id);
      return (
        remoteDevices.find((d) => d.id === plain)?.name ||
        hosts.find((d) => d.id === plain)?.name ||
        hostLabel(toExecutionHostId(id, currentDeviceId))
      );
    },
    [currentDeviceId, hosts, localDeviceLabel, remoteDevices],
  );

  const currentTargetHost = handoff
    ? toExecutionHostId(handoff.toDeviceId, currentDeviceId)
    : "local";
  const inferredFromRuns = useMemo(
    () => inferPriorDeviceFromRuns(runs, currentTargetHost, currentDeviceId),
    [currentDeviceId, currentTargetHost, runs],
  );

  const serverDeviceId = serverRow?.device_id?.trim() || null;
  const serverFromAnother = Boolean(
    !handoff &&
    serverDeviceId &&
    currentDeviceId &&
    !isLocalDeviceId(serverDeviceId, currentDeviceId),
  );
  const explicitFromAnother = Boolean(
    explicitPreviousDeviceId && !isLocalDeviceId(explicitPreviousDeviceId, currentDeviceId),
  );

  const priorHost = handoff
    ? toExecutionHostId(handoff.fromDeviceId, currentDeviceId)
    : explicitFromAnother && explicitPreviousDeviceId
      ? toExecutionHostId(explicitPreviousDeviceId, currentDeviceId)
      : serverFromAnother && serverDeviceId
        ? toExecutionHostId(serverDeviceId, currentDeviceId)
        : (inferredFromRuns?.hostId ?? null);

  const priorDeviceName = priorHost
    ? handoff?.fromDeviceName || explicitPreviousDeviceName?.trim() || nameOf(priorHost)
    : undefined;

  const targetDeviceName = handoff?.toDeviceName || localDeviceLabel;

  const inspectableSourceId = !handoff
    ? explicitFromAnother && explicitPreviousDeviceId
      ? explicitPreviousDeviceId
      : serverFromAnother && serverDeviceId
        ? serverDeviceId
        : (inferredFromRuns?.hostId ?? null)
    : null;

  useEffect(() => {
    if (!inspectableSourceId || !folder) return;
    let active = true;
    void inspectStayedBehindFiles({
      previousDeviceId: inspectableSourceId,
      folder,
      currentDeviceId,
    }).then(({ files, offline }) => {
      if (!active || deviceHandoffs.get(sessionId)) return;
      if (files.length === 0 && !offline) return;
      const prevName = explicitPreviousDeviceName?.trim() || nameOf(inspectableSourceId);
      deviceHandoffs.set(sessionId, {
        sessionId,
        fromDeviceId: toExecutionHostId(inspectableSourceId, currentDeviceId),
        fromDeviceName: prevName,
        toDeviceId: "local",
        toDeviceName: localDeviceLabel,
        previousFolder: folder,
        stayedBehindFiles: files,
        previousDeviceOffline: offline || undefined,
        movedAt: Date.now(),
      });
    });
    return () => {
      active = false;
    };
  }, [
    currentDeviceId,
    explicitPreviousDeviceName,
    folder,
    inspectableSourceId,
    localDeviceLabel,
    nameOf,
    sessionId,
  ]);

  const previousDeviceOnline = useMemo(
    () =>
      priorHost ? isDeviceHostOnline(priorHost, currentDeviceId, hosts, remoteDevices) : false,
    [currentDeviceId, hosts, priorHost, remoteDevices],
  );

  const handoffDismissalKey = useMemo(() => {
    if (!priorHost) return undefined;
    const stamp =
      handoff?.movedAt ?? inferredFromRuns?.lastRunId ?? serverRow?.updated_at ?? "handoff";
    return buildHandoffDismissalKey(priorHost, currentTargetHost, stamp);
  }, [
    currentTargetHost,
    handoff?.movedAt,
    inferredFromRuns?.lastRunId,
    priorHost,
    serverRow?.updated_at,
  ]);

  const dismissedByKey = useHandoffDismissed(sessionId, handoffDismissalKey);
  const dismissed = Boolean(handoff?.dismissedNotice) || dismissedByKey;

  const snapshotFiles = useMemo(
    () => extractPriorDeviceFiles(runs, priorHost, currentDeviceId, handoff?.movedAt),
    [currentDeviceId, handoff?.movedAt, priorHost, runs],
  );

  const stayedBehindFiles = useMemo(
    () => mergeStayedBehindFiles(handoff?.stayedBehindFiles ?? [], snapshotFiles),
    [handoff?.stayedBehindFiles, snapshotFiles],
  );

  const markers = useMemo(() => detectChatDeviceMarkers(runs, nameOf), [nameOf, runs]);

  const markerText =
    markers.markerText ??
    (priorHost && priorDeviceName
      ? `Now on ${targetDeviceName}. Earlier turns ran on ${priorDeviceName}.`
      : undefined);

  const stillUploadingDevice =
    serverFromAnother && serverRow?.active_run_id && serverDeviceId
      ? nameOf(serverDeviceId)
      : undefined;

  const uncommittedChanges =
    !dismissed && priorHost && priorDeviceName && stayedBehindFiles.length > 0
      ? {
          count: stayedBehindFiles.length,
          deviceName: priorDeviceName,
          files: stayedBehindFiles,
          online: previousDeviceOnline,
        }
      : null;

  const previousDeviceOffline =
    !dismissed &&
    priorHost &&
    priorDeviceName &&
    stayedBehindFiles.length === 0 &&
    (Boolean(handoff?.previousDeviceOffline) || !previousDeviceOnline)
      ? { deviceName: priorDeviceName }
      : null;

  const goBackToOldDevice = useMemo(() => {
    if (!priorHost || !priorDeviceName || !previousDeviceOnline) return undefined;
    return () => {
      continueChatOnDevice({
        scope,
        sessionId,
        fromDeviceId: currentTargetHost,
        fromDeviceName: targetDeviceName,
        toDeviceId: priorHost === "local" ? currentDeviceId || "local" : rawDeviceId(priorHost),
        toDeviceName: priorDeviceName,
        previousFolder: handoff?.targetFolder ?? folder,
        targetFolder: handoff?.previousFolder,
        currentDeviceId,
      });
    };
  }, [
    currentDeviceId,
    currentTargetHost,
    folder,
    handoff?.previousFolder,
    handoff?.targetFolder,
    previousDeviceOnline,
    priorDeviceName,
    priorHost,
    scope,
    sessionId,
    targetDeviceName,
  ]);

  const dismissUncommitted = useCallback(() => {
    dismissDeviceHandoffNotice(sessionId);
    if (handoffDismissalKey) {
      persistHandoffDismissal(sessionId, handoffDismissalKey);
    }
  }, [handoffDismissalKey, sessionId]);

  return {
    handoff,
    earlierTurnsDevice: priorDeviceName,
    previousDeviceOnline,
    markerText,
    offlineBranchDevice: markers.offlineBranchDevice,
    stillUploadingDevice,
    uncommittedChanges,
    previousDeviceOffline,
    goBackToOldDevice,
    dismissUncommitted,
  };
}
