import { EngineSection } from "@features/agents";
import { ChannelsSection } from "@features/agents/engine-config/channelsSection";
import { ClisSection } from "@features/agents/engine-config/clis";
import { SettingsPageScope } from "@features/settings";
import type { HubSection as HubSectionId } from "@shared/lib/hubRoute";
import { HubColumn, HubSection } from "./HubColumn";
import { HubSettingsBlocks } from "./HubSettings";

const defaultEngineScope = { page: "models", owner: "device" } as const;

/** The agents on this computer, how the person set them up and what they may do. */
export function HubAgents({ at, row }: { at?: HubSectionId; row?: string }) {
  return (
    <HubColumn at={at} row={row}>
      <HubSection id="models" title="Default engine">
        <SettingsPageScope.Provider value={defaultEngineScope}>
          <EngineSection />
        </SettingsPageScope.Provider>
      </HubSection>
      <HubSection id="engines-clis">
        <ClisSection />
      </HubSection>
      <HubSection id="engines-channels">
        <ChannelsSection />
      </HubSection>
      <HubSettingsBlocks area="agents" />
    </HubColumn>
  );
}
