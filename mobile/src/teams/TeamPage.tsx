import type { TeamSetup, SpaceTeam } from "@misty/work/tasks/taskTypes";
import { EmptyState, Notice, PageHeader, PaneLoading } from "@misty-ui/mobile";
import { useEffect, type ReactNode } from "react";
import { View } from "react-native";
import { useDoing } from "@/model/asked";
import { currentUserId } from "@/model/chatStore";
import { tasksApi, useTeam, useSetup, useTasks } from "@/model/taskStore";

/** A page about one team. What it showed last stays while the server is asked again. */
export function TeamPage({
  id,
  title,
  onBack,
  actions,
  problem,
  children,
}: {
  id: string;
  title: string;
  onBack: () => void;
  actions?: (team: SpaceTeam) => ReactNode;
  /** Why the last thing done here failed. */
  problem?: string;
  children: (team: SpaceTeam, setup: TeamSetup | undefined) => ReactNode;
}) {
  const team = useTeam(id);
  const setup = useSetup(id);
  const { ready, problem: unread, load } = useTasks();
  useEffect(() => void load(), [load]);
  const wrong = problem ?? (team && unread);
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader
        title={title}
        line={team?.name}
        onBack={onBack}
        actions={team && actions?.(team)}
      />
      {wrong ? (
        <Notice
          tone="error"
          message={wrong}
          action={problem ? undefined : { label: "Try again", onPress: () => void load() }}
          className="mx-3 mt-3"
        />
      ) : null}
      {team ? (
        children(team, setup)
      ) : ready && !unread ? (
        <EmptyState title="This team is gone" />
      ) : (
        <PaneLoading label="Opening the team" problem={unread} onRetry={() => void load()} />
      )}
    </View>
  );
}

type TeamInput = Parameters<typeof tasksApi.updateTeam>[2];
type SetupInput = Parameters<typeof tasksApi.updateSetup>[2];

/** Saves a team's fields and shows it as the server has it. */
export async function saveTeam(team: SpaceTeam, input: TeamInput) {
  const saved = await tasksApi.updateTeam(team.space_id, team.id, input);
  useTasks.setState(({ teams }) => ({
    teams: teams.map((item) => (item.id === saved.id ? saved : item)),
  }));
  // A new key renames every task in it.
  if (saved.key !== team.key) await useTasks.getState().load();
}

/** Saves how a team is set up. */
export async function saveSetup(team: SpaceTeam, input: SetupInput) {
  const saved = await tasksApi.updateSetup(team.space_id, team.id, input);
  useTasks.setState(({ setups }) => ({
    setups: [...setups.filter((item) => item.team_id !== team.id), saved],
  }));
}

/** Joins an open team. */
export async function joinTeam(team: SpaceTeam) {
  await tasksApi.addTeamMember(team.space_id, team.id, currentUserId());
  await useTasks.getState().load([team.space_id]);
}

/** Changes a team from its rows, one thing at a time, and holds why the last change failed. */
export function useTeamChanges() {
  const { doing, problem, run } = useDoing();
  return {
    doing,
    problem,
    run,
    change: (what: string, team: SpaceTeam, input: TeamInput) =>
      run(what, () => saveTeam(team, input)),
    arrange: (what: string, team: SpaceTeam, input: SetupInput) =>
      run(what, () => saveSetup(team, input)),
  };
}
