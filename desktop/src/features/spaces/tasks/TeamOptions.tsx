import type { SearchablePickerOption } from "@misty-ui/desktop";
import { TeamMark } from "./ToneIcon";
import type { TeamSetup, SpaceTeam } from "@misty/work/tasks/taskTypes";

export type SpaceName = { id: string; name: string };

/** A team's own glyph in its color, or the one every team has. */
export function teamIcon(setups: readonly TeamSetup[], teamId: string) {
  return <TeamMark setups={setups} teamId={teamId} />;
}

/** The teams to pick from, each naming its Space where there are several. */
export function teamOptions(
  teams: readonly SpaceTeam[],
  setups: readonly TeamSetup[],
  spaces: readonly SpaceName[],
): SearchablePickerOption[] {
  return spaces.flatMap((space) =>
    teams
      .filter((team) => team.space_id === space.id && !team.archived_at)
      .map((team) => ({
        value: team.id,
        label: team.name,
        icon: teamIcon(setups, team.id),
        keywords: [team.key, space.name],
        ...(spaces.length > 1 ? { detail: space.name } : {}),
      })),
  );
}
