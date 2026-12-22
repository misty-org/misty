import { AgentJobWorker } from "@/features/agents/runs/jobs/AgentJobWorker";
import { BrowserRuntimeBridge } from "@/features/browser";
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
      <DeferUntilIdle>
        <AgentJobWorker />
      </DeferUntilIdle>
    </>
  );
}
