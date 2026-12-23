import { invoke } from "@/shared/platform/native_invoke";
import { hasTauriInternals } from "@/shared/platform/tauri";

let deviceHeaders: Promise<Record<string, string>> | null = null;

export function readDeviceHeaders(): Promise<Record<string, string>> {
  if (!hasTauriInternals()) return Promise.resolve({});
  const found = (deviceHeaders ??= invoke<{ id: string; name: string } | null>(
    "server_device",
  ).then<Record<string, string>, Record<string, string>>(
    (device): Record<string, string> => {
      if (!device?.id) {
        deviceHeaders = null;
        return {};
      }
      return {
        "X-Misty-Device": device.id,
        "X-Misty-Device-Name": encodeURIComponent(device.name),
      };
    },
    () => {
      deviceHeaders = null;
      return {};
    },
  ));
  return found;
}
