import { permitCurrencySet, permitSet } from "@api/native/permit";
import { ErrorState, PaneLoading } from "@misty-ui/desktop";
import { GuardSection } from "@features/agents";
import { DesktopSettingsRow as Row } from "@features/settings";
import { DropdownControl } from "@features/settings/SettingsControls";
import { PagePermits } from "@features/spaces/permissions";
import type { HubSection as HubSectionId } from "@shared/lib/hubRoute";
import { hasTauriInternals } from "@shared/platform/tauri";
import { HubColumn, HubSection } from "./HubColumn";
import { HubSettingsBlocks } from "./HubSettings";
import { PermitExceptions } from "./permits/PermitExceptions";
import {
  PermitOutside,
  PermitProviderRules,
  PermitRecord,
  PermitYeses,
} from "./permits/PermitLists";
import { PlaceRows, SpendingRows } from "./permits/PermitRows";
import { currencies, money } from "./permits/permitWords";
import { usePermit } from "./permits/usePermit";

/** Everything agents may do, and what they have to ask about, in one place. Of all rules the strictest counts. */
export function HubPermits({ at, row }: { at?: HubSectionId; row?: string }) {
  const { permit, failed, reload, working, change } = usePermit();
  const native = hasTauriInternals();
  const own = { working, change };
  return (
    <HubColumn at={at} row={row}>
      {native && !permit ? (
        <HubSection id="agents-reach" title="Where agents may go">
          {failed ? (
            <ErrorState
              inline
              title="Couldn't read the permit"
              line="Until it can be read, agents ask about everything. Try again in a moment."
              action={{ label: "Try again", onClick: () => void reload() }}
            />
          ) : (
            <PaneLoading label="Where agents may go" inline />
          )}
        </HubSection>
      ) : null}
      {permit ? (
        <>
          <HubSection
            id="agents-reach"
            title="Where agents may go"
            description="For every agent on this computer, in every mode. Sending, publishing and deleting always ask."
          >
            <PlaceRows
              part={permit.everyone}
              working={working}
              onChange={(part) => void change(() => permitSet(null, "", part))}
            />
          </HubSection>
          <HubSection
            id="agents-spending"
            title="Spending"
            description="A purchase within both limits goes ahead by itself. Any other one asks, and so does a subscription. Bots never pay."
          >
            <SpendingRows
              part={permit.everyone}
              working={working}
              currency={permit.currency}
              spent={
                permit.spentCents
                  ? `${money(permit.spentCents, permit.currency)} spent so far`
                  : undefined
              }
              onChange={(part) => void change(() => permitSet(null, "", part))}
            />
            <Row label="Currency">
              <DropdownControl
                value={permit.currency}
                options={currencies.map((value) => ({ value, label: value }))}
                disabled={working}
                onValueChange={(value) => void change(() => permitCurrencySet(value))}
              />
            </Row>
          </HubSection>
          <HubSection
            id="agents-exceptions"
            title="Exceptions"
            description="One agent, project, chat or Bot that should be held tighter."
          >
            <PermitExceptions permit={permit} {...own} />
          </HubSection>
        </>
      ) : null}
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
      {permit ? (
        <>
          <HubSection
            id="agents-own-rules"
            title="Agents' own rules"
            description="What you set in an agent's own program holds that agent here too. You change it there."
          >
            <PermitProviderRules />
          </HubSection>
          <HubSection id="agents-answers" title="What you allowed for longer">
            <PermitYeses permit={permit} {...own} />
          </HubSection>
          <HubSection
            id="agents-outside"
            title="Agents from outside Misty"
            description="Folders where an agent you start in another program may use Misty."
          >
            <PermitOutside permit={permit} {...own} />
          </HubSection>
        </>
      ) : null}
      <HubSettingsBlocks area="permits" />
      {permit ? (
        <HubSection id="agents-record" title="What agents did">
          <PermitRecord />
        </HubSection>
      ) : null}
    </HubColumn>
  );
}
