import { useMemo } from "react";
import { diskPathOf, parseRemoteFolder } from "@misty/core/project/remoteFolder";
import { useHostsStore } from "@features/account";
import { useCurrentDeviceId } from "@features/account/remoteDevices";
import { resolveBuildThreadHostState, type BuildThread } from "./buildThreads";

/** Which computer runs a chat, and what that one calls the folder it works in. */
export interface ThreadPlace {
  /** The account ID of the computer. Null for this one. */
  host: string | null;
  checkout: string;
  /** The folder is on a server, where Misty's background program doesn't run. */
  onServer: boolean;
}

type Devices = Parameters<typeof resolveBuildThreadHostState>[2];

export function threadPlaceOf(
  thread: BuildThread,
  currentDeviceId: string | null,
  devices: Devices,
): ThreadPlace {
  const state = resolveBuildThreadHostState(thread, currentDeviceId, devices);
  const at = parseRemoteFolder(thread.checkoutPath);
  const folderHost = at?.kind === "device" && at.name !== currentDeviceId ? at.name : null;
  return {
    host: state.isRemote ? (state.hostDeviceId ?? null) : folderHost,
    checkout: diskPathOf(thread.checkoutPath),
    onServer: at?.kind === "ssh" || Boolean(at && parseRemoteFolder(at.path)),
  };
}

export function useThreadPlace(thread: BuildThread): ThreadPlace {
  const devices = useHostsStore((state) => state.devices);
  const currentDeviceId = useCurrentDeviceId();
  return useMemo(
    () => threadPlaceOf(thread, currentDeviceId, devices),
    [currentDeviceId, devices, thread],
  );
}
