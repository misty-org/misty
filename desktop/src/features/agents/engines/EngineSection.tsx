import { Download } from "lucide-react";
import {
  DesktopSettingsRow as Row,
  useDevicePreferences,
  useSettingsStore,
} from "@/features/settings";
import { AgentLogo, EmptyState } from "@misty-ui/desktop";
import { DropdownControl } from "@/features/settings/SettingsControls";
import { openHubSection } from "@/shared/lib/hubRoute";
import { setDefaultEngine, useDefaultEngine } from "./defaultEngine";

export function EngineSection() {
  const { engine, choices, ready } = useDefaultEngine();
  const working = useSettingsStore((state) => state.working);
  const prefsReady = useDevicePreferences((state) => state.ready);
  if (ready && !choices.length)
    return (
      <EmptyState
        inline
        title="Install an engine Misty can use"
        line="Misty's own work needs an engine that takes images, Misty's tools and searches the web, such as Claude Code or Codex."
        action={{
          label: "Install an engine",
          icon: Download,
          onClick: () => openHubSection("engines-clis"),
        }}
      />
    );
  return (
    <Row label="Default engine" description="Runs everything Misty does for you.">
      <DropdownControl
        value={engine?.id ?? ""}
        options={choices.map((item) => ({
          value: item.id,
          icon: <AgentLogo agent={item.id} name={item.name} />,
          label: item.name,
        }))}
        disabled={working || !prefsReady || !ready}
        onValueChange={(next) => void setDefaultEngine(next)}
      />
    </Row>
  );
}
