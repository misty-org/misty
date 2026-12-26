import { FolderPlus } from "lucide-react";
import { SearchablePicker, type SearchablePickerOption } from "@misty/ui";
import { TeamMark } from "./ToneIcon";
import type { TeamSetup, SpaceTeam } from "@misty/work/tasks/task_types";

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

const everyTeam = { value: "", id: "every-team", label: "All teams" };

/** Which team the page shows, or all of them. */
export function TeamPicker({
  team,
  teams,
  setups,
  spaces,
  onPick,
  onNewTeam,
}: {
  team?: SpaceTeam;
  teams: readonly SpaceTeam[];
  setups: readonly TeamSetup[];
  spaces: readonly SpaceName[];
  /** Given nothing for every team. */
  onPick(teamId: string | undefined): void;
  onNewTeam?(): void;
}) {
  if (!teams.length && !onNewTeam) return null;
  return (
    <SearchablePicker
      label="Team"
      value={team?.id ?? ""}
      options={[everyTeam, ...teamOptions(teams, setups, spaces)]}
      searchLabel="Search teams"
      emptyLabel="No teams match"
      onPick={(id) => onPick(id || undefined)}
      actions={
        onNewTeam ? [{ icon: FolderPlus, label: "New team", onSelect: onNewTeam }] : undefined
      }
      className="min-w-0 max-w-full font-semibold"
    />
  );
}
