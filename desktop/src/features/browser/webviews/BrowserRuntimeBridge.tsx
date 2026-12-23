import { useBrowserSession } from "@/features/browser/place/browser_session";
import { useBrowserNativeEvents } from "./use_browser_native_events";
import { useBrowserOverlaySuspension, useBrowserPointerSuspension } from "./use_browser_suspension";

export { browserBlockingOverlayOpen } from "@/features/app-windows";

export function BrowserRuntimeBridge() {
  useBrowserSession();
  useBrowserPointerSuspension();
  useBrowserOverlaySuspension();
  useBrowserNativeEvents();
  return null;
}
