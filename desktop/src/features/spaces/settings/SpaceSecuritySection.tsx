import { useCallback, useEffect, useState } from "react";
import {
  InlineLink,
  PaneLoading,
  SettingsRow,
  SettingsSection,
  Switch,
  notify,
} from "@misty-ui/desktop";
import { useUserStore } from "@/features/account";
import { openSettings } from "@/features/settings";
import type { Space } from "@/features/spaces/api/dto/entities";
import { useSettingsDraftEntry } from "@/features/spaces/components/SettingsDrafts";
import { errorText } from "@/shared/lib/format";
import { canManageSecurity } from "@misty/work/spaces/spaceSettingsPages";
import {
  isSecondFactorNeeded,
  spaceSecurityAPI,
  turnOnSecondFactor,
  type SpaceSecurity,
} from "./spaceSecurity";

export function SpaceSecuritySection({ space }: { space: Space }) {
  if (!canManageSecurity(space)) return null;
  return <SecurityRows space={space} />;
}

function SecurityRows({ space }: { space: Space }) {
  const hasSecondFactor = useUserStore((state) => Boolean(state.me?.second_factor));
  const [saved, setSaved] = useState<SpaceSecurity | null>(null);
  const [error, setError] = useState("");
  const [staged, setStaged] = useState<SpaceSecurity | null>(null);

  const load = useCallback(() => {
    setError("");
    spaceSecurityAPI
      .get(space.id)
      .then(setSaved)
      .catch((reason: unknown) => setError(errorText(reason)));
  }, [space.id]);
  useEffect(load, [load]);

  const shown = staged ?? saved;
  const pending =
    staged &&
    saved &&
    (staged.approve_joins !== saved.approve_joins ||
      staged.require_second_factor !== saved.require_second_factor)
      ? staged
      : null;

  useSettingsDraftEntry(
    `space-security-${space.id}`,
    pending
      ? {
          save: async () => {
            try {
              setSaved(await spaceSecurityAPI.set(space.id, pending));
              setStaged(null);
            } catch (reason) {
              if (isSecondFactorNeeded(reason))
                notify({
                  message: "Turn on two-factor authentication for your account first.",
                  tone: "error",
                  action: turnOnSecondFactor,
                });
              throw reason;
            }
          },
          discard: () => setStaged(null),
        }
      : null,
  );

  const change = (patch: Partial<SpaceSecurity>) => {
    if (shown) setStaged({ ...shown, ...patch });
  };

  return (
    <SettingsSection title="Security">
      {shown ? (
        <>
          <SettingsRow
            label="Require two-factor authentication"
            description={
              hasSecondFactor || shown.require_second_factor ? (
                "Members without it can't open this Space until they turn it on"
              ) : (
                <>
                  Turn it on for your own account first.{" "}
                  <InlineLink onClick={() => openSettings("two-factor")}>Turn on</InlineLink>
                </>
              )
            }
          >
            <Switch
              aria-label="Require two-factor authentication"
              checked={shown.require_second_factor}
              disabled={!hasSecondFactor && !shown.require_second_factor}
              onCheckedChange={(next) => change({ require_second_factor: next === true })}
            />
          </SettingsRow>
          <SettingsRow
            label="Approve joins"
            description="Someone who accepts an invitation waits until an admin lets them in"
          >
            <Switch
              aria-label="Approve joins"
              checked={shown.approve_joins}
              onCheckedChange={(next) => change({ approve_joins: next === true })}
            />
          </SettingsRow>
        </>
      ) : (
        <PaneLoading
          label="Loading security settings"
          inline
          what="the Space's security settings"
          error={error || null}
          onRetry={load}
        />
      )}
    </SettingsSection>
  );
}
