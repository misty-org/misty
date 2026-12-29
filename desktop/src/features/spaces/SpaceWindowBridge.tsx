import { useEffect } from "react";
import { useSpacesStore } from "@/features/spaces/core";
import { useAgentAccountId } from "@/features/agents";
import { startProfileWindow, switchSpaceWindow, useSpaceWindowStore } from "@/features/app-windows";
import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";

/** The Space a new window opens in. */
const lastSpace = createDeviceSettingMap<string>({
  scope: "shell.last-space.v1",
  normalize: (raw) => (typeof raw === "string" && raw ? raw : undefined),
});

/** Every window shows one Space: its own, or the one used last when it has none or that one is gone. */
export function SpaceWindowBridge() {
  const account = useAgentAccountId();
  const spaces = useSpacesStore((state) => state.spaces);
  const ready = useSpacesStore((state) => state.snapshotReady);
  const current = useSpaceWindowStore((state) => state.identity.spaceId);
  useEffect(() => startProfileWindow(), []);
  useEffect(() => {
    if (!ready) return;
    const joined = (id: string | null | undefined) => spaces.find((space) => space.id === id)?.id;
    if (joined(current)) {
      if (account && lastSpace.get(account) !== current) lastSpace.set(account, current!);
      return;
    }
    const target = joined(account ? lastSpace.get(account) : null) ?? spaces[0]?.id ?? null;
    if (target !== current) switchSpaceWindow(target);
  }, [account, current, ready, spaces]);
  return null;
}
