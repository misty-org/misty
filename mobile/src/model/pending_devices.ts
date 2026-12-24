import type { DeviceConfirmationRequest } from "@misty/work/devices/device_trust_types";
import { useEffect } from "react";
import { deviceTrustApi, useDeviceTrust } from "./device_trust_store";

/** Devices that signed in to the account and wait to be confirmed, the newest first. */
export const pendingDevices = (all: DeviceConfirmationRequest[]) =>
  all
    .filter((item) => item.state === "pending" && Date.parse(item.expires_at) > Date.now())
    .sort((a, b) => Date.parse(b.created_at) - Date.parse(a.created_at));

/** Looks for devices that wait to be confirmed for as long as a page is open, also before the app itself is. */
export function useWatchedDevices() {
  const all = useDeviceTrust((state) => state.confirmations);
  useEffect(() => {
    let gone = false;
    const look = () =>
      deviceTrustApi.listConfirmations().then(
        (confirmations) => !gone && useDeviceTrust.setState({ confirmations }),
        () => undefined,
      );
    void look();
    const timer = setInterval(() => void look(), 3000);
    return () => {
      gone = true;
      clearInterval(timer);
    };
  }, []);
  return pendingDevices(all);
}
