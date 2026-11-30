import { AgentJobWorker } from "@/features/agents";
import { MistyContextBridgeHost } from "@/features/agents";
import { BrowserContextMenuBridge } from "@/features/agents";
import { BrowserRuntimeBridge } from "@/features/browser";
import { ReceivedFilesBridge } from "@/features/files";
import { FacesConsentDialog } from "@/features/models";
import { DeferUntilIdle } from "./DeferUntilIdle";
import { SettingsOverlay } from "./SettingsOverlays";

export function DesktopShellOverlays(props: {
  settingsOpen: boolean;
  onCloseSettings: () => void;
  userId: string | undefined;
}) {
  return (
    <>
      <SettingsOverlay open={props.settingsOpen} onClose={props.onCloseSettings} />
      <BrowserRuntimeBridge />
      <BrowserContextMenuBridge />
      <DeferUntilIdle>
        <MistyContextBridgeHost />
        <AgentJobWorker />
        <ReceivedFilesBridge />
        <FacesConsentDialog />
      </DeferUntilIdle>
    </>
  );
}
