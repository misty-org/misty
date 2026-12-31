import { ChoiceGroup, ChoiceList, Text } from "@misty-ui/desktop";
import { useSpaceTeams } from "@/features/spaces/tasksBeside";
import { memberCountLabel } from "@misty/work/spaces/sharedWorkspaceAccess";
import type { SharedAccessScope } from "@misty/work/spaces/sharedWorkspaces";

/** Chooses between Space-wide access and one or more chosen Space teams in one step. */
export function SharedTeamPicker({
  spaceId,
  spaceName,
  scope,
  selectedTeamIds,
  disabled,
  onScopeChange,
  onToggleTeam,
}: {
  spaceId: string;
  spaceName: string;
  scope: SharedAccessScope;
  selectedTeamIds: readonly string[];
  disabled?: boolean;
  onScopeChange(scope: SharedAccessScope): void;
  onToggleTeam(teamId: string): void;
}) {
  const teams = useSpaceTeams(scope === "restricted" ? spaceId : "").filter(
    (team) => !team.archived_at,
  );

  return (
    <div className="grid gap-2">
      <Text size="control" weight="medium">
        Who can access
      </Text>
      <ChoiceGroup
        label="Workspace access"
        value={scope}
        disabled={disabled}
        options={[
          { value: "space", label: `Everyone in ${spaceName}` },
          { value: "restricted", label: "Chosen teams" },
        ]}
        onChange={onScopeChange}
      />
      {scope === "restricted" ? (
        teams.length ? (
          <ChoiceList
            multiple
            label="Space teams"
            disabled={disabled}
            options={teams.map((team) => ({
              value: team.id,
              label: team.name,
              description: team.private
                ? `${memberCountLabel(team.member_count)}, private team`
                : memberCountLabel(team.member_count),
            }))}
            selected={selectedTeamIds}
            onSelect={onToggleTeam}
          />
        ) : (
          <Text size="meta" tone="muted" wrap>
            No active teams in this Space yet. Only you will have access until you invite people.
          </Text>
        )
      ) : null}
    </div>
  );
}
