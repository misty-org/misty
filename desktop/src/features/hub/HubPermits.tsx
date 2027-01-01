import { GuardSection } from "@features/agents";
import { PagePermits } from "@features/spaces/permissions";
import type { HubSection as HubSectionId } from "@shared/lib/hubRoute";
import { HubColumn, HubSection } from "./HubColumn";
import { HubSettingsBlocks } from "./HubSettings";

/** Everything agents may do, and what they have to ask about, in one place. */
export function HubPermits({ at, row }: { at?: HubSectionId; row?: string }) {
  return (
    <HubColumn at={at} row={row}>
      <HubSection
        id="agents-guard"
        title="Always ask first"
        description="For every agent on this computer, in every mode. Nothing but your yes lets it through."
      >
        <GuardSection />
      </HubSection>
      <HubSection
        id="agents-pages"
        title="Pages"
        description="For your own agents and Bots, on all your devices. A Space can be stricter."
      >
        <PagePermits />
      </HubSection>
      <HubSettingsBlocks area="permits" />
    </HubColumn>
  );
}
