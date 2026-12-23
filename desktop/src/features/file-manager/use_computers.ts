import { useEffect, useMemo } from "react";
import { create } from "zustand";
import { computerDevicesOf, useRemoteDevicesStore, useUserStore } from "@/features/account";
import { invoke } from "@/shared/platform/native_invoke";
import { refreshComputer } from "./store/listing_cache";

export interface OtherComputer {
  id: string;
  name: string;
  /** Why its files can't be reached now. Left out when they may be. */
  away?: "Offline" | "Remote control off";
}

/** This computer's own id, which is left out of the list. */
const useOwnDevice = create<{ id: string | null }>(() => ({ id: null }));

type Row = ReturnType<typeof computerDevicesOf>[number];

const awayOf = (row: Row): OtherComputer["away"] =>
  !row.online ? "Offline" : row.remote_control ? undefined : "Remote control off";

/** The person's other computers. An open folder of one is read again when that one comes back. */
export function useOtherComputers(): OtherComputer[] {
  const account = useUserStore((state) => state.me?.id || state.accountId);
  const devices = useRemoteDevicesStore((state) => state.devices);
  const own = useOwnDevice((state) => state.id);
  useEffect(() => {
    if (!account) return;
    let live = true;
    void useRemoteDevicesStore.getState().load();
    void invoke<{ id: string } | null>("server_device").then(
      (device) => live && useOwnDevice.setState({ id: device?.id ?? null }),
      () => undefined,
    );
    const stop = useRemoteDevicesStore.subscribe((now, before) => {
      if (now.devices === before.devices) return;
      const wasAway = new Set(before.devices.filter(awayOf).map((row) => row.id));
      for (const row of now.devices)
        if (wasAway.has(row.id) && !awayOf(row)) refreshComputer(row.id);
    });
    return () => {
      live = false;
      stop();
    };
  }, [account]);
  return useMemo(
    () =>
      // Until this computer knows its own id, it can't tell itself from the others.
      account && own
        ? computerDevicesOf(devices)
            .filter((row) => row.id !== own)
            .map((row) => ({ id: row.id, name: row.name, away: awayOf(row) }))
        : [],
    [account, own, devices],
  );
}
