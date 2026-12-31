import { useCallback, useEffect, useState, type ReactNode } from "react";
import {
  OptionSelect,
  PaneLoading,
  SettingsRow,
  SettingsSection,
  Text,
  notify,
} from "@misty-ui/desktop";
import type { Space } from "@/features/spaces/api/dto/entities";
import { spacesAPI } from "@/features/spaces/api/api";

type DMPolicy = "everyone" | "shared_role" | "none";

const policyOptions: Array<{ value: DMPolicy; label: string }> = [
  { value: "everyone", label: "Everyone in this Space" },
  { value: "shared_role", label: "Only people who share a role with me" },
  { value: "none", label: "Nobody" },
];

const minDaysOptions = [
  { value: "0", label: "Any member" },
  { value: "1", label: "In this Space for at least 1 day" },
  { value: "7", label: "In this Space for at least 7 days" },
  { value: "30", label: "In this Space for at least 30 days" },
];

export function SpaceDMPrivacyPage({
  space,
  bar,
}: {
  space: Space;
  bar?: (controls: { start?: ReactNode; actions?: ReactNode }) => ReactNode;
}) {
  const [policy, setPolicy] = useState<DMPolicy>("everyone");
  const [minDays, setMinDays] = useState(0);
  const [loading, setLoading] = useState(true);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const prefs = await spacesAPI.myDMPrivacy(space.id);
      setPolicy(prefs.dm_policy);
      setMinDays(prefs.dm_min_member_days);
    } catch {
      notify({ message: "Could not load direct message privacy settings.", tone: "error" });
    } finally {
      setLoading(false);
    }
  }, [space.id]);

  useEffect(() => {
    void load();
  }, [load]);

  const update = async (nextPolicy: DMPolicy, nextDays: number) => {
    const prevPolicy = policy;
    const prevDays = minDays;
    setPolicy(nextPolicy);
    setMinDays(nextDays);
    try {
      await spacesAPI.setMyDMPrivacy(space.id, {
        dm_policy: nextPolicy,
        dm_min_member_days: nextDays,
      });
      notify({
        message: "Direct message privacy updated.",
        action: {
          label: "Undo",
          onSelect: () => {
            setPolicy(prevPolicy);
            setMinDays(prevDays);
            void spacesAPI
              .setMyDMPrivacy(space.id, {
                dm_policy: prevPolicy,
                dm_min_member_days: prevDays,
              })
              .catch(() => undefined);
          },
        },
      });
    } catch {
      setPolicy(prevPolicy);
      setMinDays(prevDays);
      notify({ message: "Could not save privacy settings.", tone: "error" });
    }
  };

  return (
    <div className="flex flex-col gap-4">
      {bar?.({
        start: (
          <Text as="h2" size="control" weight="semibold" tone="bright">
            My privacy
          </Text>
        ),
      })}
      {loading ? (
        <PaneLoading label="Loading privacy settings" inline />
      ) : (
        <SettingsSection title="Direct messages">
          <SettingsRow
            label="Who can start a DM with you"
            description="Applies to new direct messages in this Space. Existing DMs stay open."
          >
            <OptionSelect
              value={policy}
              onValueChange={(value) => void update(value as DMPolicy, minDays)}
              options={policyOptions}
            />
          </SettingsRow>
          <SettingsRow
            label="Member wait period"
            description="Require new Space members to wait before starting a DM with you."
            disabled={policy === "none"}
          >
            <OptionSelect
              value={String(minDays)}
              disabled={policy === "none"}
              onValueChange={(value) => void update(policy, Number(value))}
              options={minDaysOptions}
            />
          </SettingsRow>
        </SettingsSection>
      )}
    </div>
  );
}
