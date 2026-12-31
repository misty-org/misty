import { useBrowserSession } from "@/features/browser/place/browserSession";
import { useBrowserNativeEvents } from "./useBrowserNativeEvents";
import { useBrowserOverlaySuspension, useBrowserPointerSuspension } from "./useBrowserSuspension";

export { browserBlockingOverlayOpen } from "@/features/app-windows";

export function BrowserRuntimeBridge() {
  useBrowserSession();
  useBrowserPointerSuspension();
  useBrowserOverlaySuspension();
  useBrowserNativeEvents();
  return null;
}
