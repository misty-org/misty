import { invoke } from "@tauri-apps/api/core";
import { desktopOs } from "@/shared/platform/desktop_os";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { captureAttachmentFromDataUrl } from "@/features/agents/runs/invocations/capture_attachment";

interface MistyScreenStatus {
  supported: boolean;
  allowed: boolean;
  external?: boolean;
  shortcutRegistered?: boolean;
}
export async function screenStatus(request = false): Promise<MistyScreenStatus> {
  if (!hasTauriInternals()) return { supported: false, allowed: false };
  return invoke("misty_screen_status", { request });
}
export async function captureMistyScreen() {
  const status = await screenStatus(true);
  if (!status.allowed)
    throw new Error(
      desktopOs() === "macos"
        ? "Allow screen recording in System Settings so Misty can read the current window."
        : "Misty can't read the current window on this computer.",
    );
  const result = await invoke<{
    error?: string;
    dataUrl: string;
    width: number;
    height: number;
    appName: string;
    title: string;
  }>("misty_screen_capture");
  if (result.error) throw new Error(result.error);
  return {
    capture: await captureAttachmentFromDataUrl(result.dataUrl, result.width, result.height),
    label: result.title ? `${result.title} in ${result.appName}` : result.appName,
  };
}
