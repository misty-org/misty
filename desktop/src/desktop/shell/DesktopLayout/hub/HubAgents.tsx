import { useEffect } from "react";
import { EngineSection } from "@/features/agents";
import { ChannelsSection } from "@/features/engine-config/channels_section";
import { ClisSection } from "@/features/engine-config/clis";
import { SettingsPageScope, useSettingsStore } from "@/features/settings";
import type { HubSection as HubSectionId } from "@/shared/lib/hub_route";
import { HubColumn, HubSection } from "./HubColumn";

const defaultEngineScope = { page: "models", owner: "device" } as const;

/** The agents on this computer, and how the person set them up. */
export function HubAgents({ at }: { at?: HubSectionId }) {
  const settings = useSettingsStore((state) => state.settings);
  const load = useSettingsStore((state) => state.load);
  useEffect(() => {
    if (!settings) void load();
  }, [settings, load]);
  return (
    <HubColumn at={at}>
      <HubSection id="models" title="Default engine">
        <SettingsPageScope.Provider value={defaultEngineScope}>
          <EngineSection />
        </SettingsPageScope.Provider>
      </HubSection>
      <HubSection id="engines-clis" title="Installed">
        <ClisSection />
      </HubSection>
      <HubSection id="engines-channels">
        <ChannelsSection />
      </HubSection>
    </HubColumn>
  );
}
