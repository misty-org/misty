import { useCallback } from "react";
import { useBots } from "@/state/botStore";
import { useDeviceTrust } from "@/state/deviceTrustStore";
import { useStore } from "@/state/store";

/** The name of a computer or phone of the owner, from its ID. */
export function useDeviceName() {
  const devices = useDeviceTrust((state) => state.devices);
  const computers = useStore((state) => state.computers);
  return useCallback(
    (id: string) => devices.find((device) => device.device_id === id)?.name || computers.find((computer) => computer.id === id)?.name || "A removed device",
    [computers, devices],
  );
}

/** The name of one of my Bots, from its ID. */
export function useBotName() {
  const bots = useBots((state) => state.bots);
  return useCallback((id: string) => (id ? (bots.find((bot) => bot.id === id)?.name ?? "A deleted Bot") : "One of my chats"), [bots]);
}
