import { useEffect, useMemo, useState } from "react";
import { Monitor } from "lucide-react";
import {
  DropdownMenu,
  DropdownMenuContent,
  MenuItem,
  PathLineButton,
  DropdownMenuTrigger,
  Text,
  deviceIcons,
  type devicePlatform,
} from "@misty-ui/desktop";
import {
  listReachableDevices,
  type DevicePickerRequirements,
} from "@misty/core/devices/devicePicker";
import { trustedDevice } from "@misty/core/devices/deviceRows";
import { createDeviceTrustApi } from "@misty/core/devices/deviceTrustApi";
import type { TrustedDeviceRecord } from "@misty/core/devices/deviceTrustTypes";
import { parseHostId } from "@misty/core/project/remoteFolder";
import { apiRequest } from "@api/client/request";
import { useHostsStore } from "@features/account";
import { sessionDevices } from "@features/settings/environment";
import { resolveReachableThreadDevice } from "@features/agents/composerControls";
import { useCurrentDeviceId } from "@features/account/remoteDevices";
import { useBuildThread } from "./buildThreads";
import { continueChatOnDevice } from "./workspaces/elsewhere/deviceHandoff";

export interface DeviceReadiness {
  canSend: boolean;
  selectedDeviceId: string | null;
  label: string;
  reason?: string;
}

interface FolderHost {
  id: string;
  label: string;
  online: boolean;
}

/** A paired computer goes by its plain device id, and an SSH server by its whole address. */
function folderHostDeviceId(hostId: string): string {
  const host = parseHostId(hostId);
  return host?.kind === "device" ? host.name : hostId;
}

/** The computer a folder is on, for when the account's devices don't say. */
function folderHostRecord(folderHost: FolderHost): TrustedDeviceRecord {
  return {
    device_id: folderHostDeviceId(folderHost.id),
    name: folderHost.label,
    platform: "macos",
    main: false,
    remote_control: true,
    online: folderHost.online,
    host_online: folderHost.online,
    confirmed_at: "1970-01-01T00:00:00Z",
    confirmed_by_device_id: "",
    user_present_jkt: "",
    background_jkt: "",
    capabilities: {
      providers: {},
      workspace_ids: [],
      browser_available: false,
      command_lock: "none",
      biometric_step_up: false,
      misty_version: "",
      supported_ops: [],
    },
    revoked_at: null,
    last_seen_at: "",
  };
}

/** The computer a chat runs on, as the first part of the line under its message box. */
export function WorkspaceDeviceMenu({
  scope,
  sessionId,
  workspaceDefaultHostId,
  folder,
  folderHost,
  folderHere = false,
  localDevice,
  trustedDevices: providedTrustedDevices,
  requirements,
  disabled,
  onReadinessChange,
}: {
  scope: string;
  sessionId?: string;
  workspaceDefaultHostId?: string | null;
  /** Optional current folder path used to inspect stayed-behind local files on move. */
  folder?: string;
  /** The other computer the folder is on. SSH servers stay pinned; paired computers can move. */
  folderHost?: FolderHost;
  /** Whether the project's folder is linked on this computer. */
  folderHere?: boolean;
  localDevice: { platform: ReturnType<typeof devicePlatform>; label: string };
  trustedDevices?: readonly TrustedDeviceRecord[];
  requirements?: Omit<DevicePickerRequirements, "currentDesktopDeviceId">;
  disabled: boolean;
  onReadinessChange?: (readiness: DeviceReadiness) => void;
}) {
  const hostRows = useHostsStore((state) => state.devices);
  const currentDeviceId = useCurrentDeviceId();
  const folderServer = parseHostId(folderHost?.id)?.kind === "ssh";
  const [loadedTrusted, setLoadedTrusted] = useState<TrustedDeviceRecord[]>([]);

  useEffect(() => {
    if (providedTrustedDevices) return;
    let active = true;
    void createDeviceTrustApi(apiRequest)
      .listDevices()
      .then((rows) => {
        if (active) setLoadedTrusted(rows);
      })
      .catch(() => undefined);
    return () => {
      active = false;
    };
  }, [providedTrustedDevices]);

  const trusted = useMemo<readonly TrustedDeviceRecord[]>(() => {
    // An SSH server is never one of the account's devices.
    if (folderHost && folderServer) return [folderHostRecord(folderHost)];
    if (providedTrustedDevices) return providedTrustedDevices;
    if (loadedTrusted.length > 0) return loadedTrusted;
    if (folderHost) return [folderHostRecord(folderHost)];
    if (hostRows.length > 0) return hostRows.map(trustedDevice);
    return [
      {
        device_id: currentDeviceId || "local",
        name: localDevice.label,
        platform:
          localDevice.platform === "mac"
            ? "macos"
            : localDevice.platform === "windows"
              ? "windows"
              : "linux",
        main: true,
        remote_control: true,
        online: true,
        host_online: true,
        confirmed_at: "1970-01-01T00:00:00Z",
        confirmed_by_device_id: "",
        user_present_jkt: "",
        background_jkt: "",
        capabilities: {
          providers: {
            claude: { installed: true, signed_in: true },
            codex: { installed: true, signed_in: true },
          },
          workspace_ids: [],
          browser_available: localDevice.platform === "mac",
          command_lock: localDevice.platform === "mac" ? "macos_seatbelt" : "linux_landlock",
          biometric_step_up: localDevice.platform === "mac",
          misty_version: "",
          supported_ops: [],
        },
        revoked_at: null,
        last_seen_at: "",
      },
    ];
  }, [
    currentDeviceId,
    folderHost,
    folderServer,
    hostRows,
    loadedTrusted,
    localDevice,
    providedTrustedDevices,
  ]);

  const effectiveSessionId = sessionId || `draft:${scope}`;
  const chosenEntry = sessionDevices.useEntry(effectiveSessionId);
  const buildThread = useBuildThread(scope, sessionId);

  // Build threads pass their own local thread ID (`bthr_*`) as `workspaceId`, which is never in
  // another device's synced `capabilities.workspace_ids`. Folder grants are re-verified on the
  // target computer when sending instead of falsely blocking every other computer here.
  const isBuildThreadWorkspace = Boolean(
    requirements?.workspaceId &&
    (Boolean(buildThread) ||
      (requirements.workspaceId === effectiveSessionId &&
        requirements.workspaceId.startsWith("bthr_"))),
  );

  const folderDeviceId = folderHost
    ? folderHostDeviceId(folderHost.id)
    : folderHere
      ? currentDeviceId || "local"
      : null;
  const reachable = useMemo(
    () =>
      listReachableDevices(trusted, {
        ...requirements,
        workspaceId: isBuildThreadWorkspace ? undefined : requirements?.workspaceId,
        // The agents offered for a folder on a server are the ones that server listed itself.
        provider: folderServer ? undefined : requirements?.provider,
        workspaceDeviceId: folderDeviceId,
        currentDesktopDeviceId: currentDeviceId || "local",
      }),
    [trusted, requirements, isBuildThreadWorkspace, currentDeviceId, folderDeviceId, folderServer],
  );

  const resolved = useMemo(
    () =>
      resolveReachableThreadDevice({
        // An SSH server is not an account device and stays pinned; paired computers allow moving.
        sessionId: folderServer ? undefined : effectiveSessionId,
        defaultDeviceId:
          buildThread?.deviceId ??
          folderHost?.id ??
          workspaceDefaultHostId ??
          (currentDeviceId || "local"),
        currentDesktopDeviceId: currentDeviceId || "local",
        reachable,
      }),
    // eslint-disable-next-line react-hooks/exhaustive-deps -- re-evaluate when sessionDevices entry changes
    [
      effectiveSessionId,
      folderServer,
      buildThread?.deviceId,
      folderHost?.id,
      workspaceDefaultHostId,
      currentDeviceId,
      reachable,
      chosenEntry,
    ],
  );

  useEffect(() => {
    onReadinessChange?.({
      canSend: resolved.canSend,
      selectedDeviceId: resolved.selectedDeviceId,
      label: resolved.label,
      reason: resolved.reason,
    });
  }, [
    onReadinessChange,
    resolved.canSend,
    resolved.label,
    resolved.reason,
    resolved.selectedDeviceId,
  ]);

  const isCurrent =
    resolved.selectedDeviceId !== null &&
    resolved.selectedDeviceId === (currentDeviceId || "local");
  const DeviceIcon = isCurrent ? deviceIcons[localDevice.platform] : Monitor;

  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <PathLineButton
          aria-label={`Thread execution device: ${resolved.label}`}
          icon={DeviceIcon}
          label={resolved.label}
          disabled={disabled}
        />
      </DropdownMenuTrigger>
      <DropdownMenuContent align="start" side="top">
        {reachable.length === 0 ? (
          <div className="px-2 py-2">
            <Text size="caption" tone="muted" wrap>
              No reachable computers
            </Text>
          </div>
        ) : (
          reachable.map((option) => {
            const dev = option.device;
            const selected = dev.device_id === resolved.selectedDeviceId;
            const isLocalOption = dev.device_id === (currentDeviceId || "local");
            const statusText = !option.eligible
              ? option.unmetReasons.join(", ")
              : selected
                ? "Selected"
                : isLocalOption
                  ? resolved.selectedDeviceId && !isCurrent
                    ? "Continue here"
                    : "This computer"
                  : "Online";
            return (
              <MenuItem
                key={dev.device_id}
                disabled={!option.eligible}
                label={dev.name || dev.device_id}
                count={
                  <Text bare size="meta" tone="muted">
                    {statusText}
                  </Text>
                }
                onSelect={() => {
                  if (!option.eligible) return;
                  continueChatOnDevice({
                    scope,
                    sessionId: effectiveSessionId,
                    fromDeviceId:
                      resolved.selectedDeviceId ??
                      buildThread?.deviceId ??
                      folderHost?.id ??
                      (currentDeviceId || "local"),
                    fromDeviceName:
                      resolved.selectedDeviceId !== null
                        ? resolved.label
                        : buildThread?.deviceName || folderHost?.label || localDevice.label,
                    toDeviceId: dev.device_id,
                    toDeviceName: dev.name || dev.device_id,
                    previousFolder: folder ?? buildThread?.checkoutPath,
                    currentDeviceId,
                  });
                }}
              />
            );
          })
        )}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
