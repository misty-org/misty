import type { SpaceTeam } from "@misty/core/tasks/taskTypes";
import { shortRepoName } from "@misty/core/tasks/teamSource";
import {
  Button,
  EmptyState,
  GroupRow,
  IconButton,
  Notice,
  PageHeader,
  PaneLoading,
  RowGroup,
  SectionHeading,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Plus, Tag } from "lucide-react-native";
import { useEffect } from "react";
import { ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useDoing } from "@/state/asked";
import { useChats } from "@/state/chatStore";
import { isActive, useSpaceTeams, useTasks } from "@/state/taskStore";
import type { Pages } from "@/app/shell/pages";
import { TeamMark } from "@/features/tasks/TeamMark";
import { joinTeam } from "./TeamPage";

/** The open Space's teams, and those put away. */
export function TeamsScreen({ navigation }: NativeStackScreenProps<Pages, "Teams">) {
  const { ready, problem, load } = useTasks();
  const spaceId = useChats((state) => state.spaceId);
  const teams = useSpaceTeams();
  const { doing, problem: refused, run } = useDoing();
  const { bottom } = useSafeAreaInsets();
  useEffect(() => void load(), [load]);
  const row = (team: SpaceTeam) => (
    <GroupRow
      key={team.id}
      face={<TeamMark id={team.id} />}
      label={team.name}
      line={[team.key, team.private && "Private", shortRepoName(team.repository_url)]
        .filter(Boolean)
        .join(" · ")}
      lines={1}
      value={
        team.role && team.task_count ? `${team.done_count} of ${team.task_count} done` : undefined
      }
      end={
        team.role ? undefined : (
          <Button
            size="sm"
            label="Join"
            accessibilityLabel={`Join ${team.name}`}
            busy={doing === team.id}
            disabled={Boolean(doing)}
            onPress={() => void run(team.id, () => joinTeam(team))}
          />
        )
      }
      onPress={() => navigation.navigate("Team", { id: team.id })}
    />
  );
  const away = teams.filter((team) => !isActive(team));
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader
        title="Teams"
        onBack={navigation.goBack}
        actions={
          <IconButton label="New team" icon={Plus} onPress={() => navigation.navigate("NewTeam")} />
        }
      />
      {!ready ? (
        <PaneLoading label="Reading your teams" problem={problem} onRetry={() => void load()} />
      ) : (
        <ScrollView
          className="flex-1"
          contentContainerClassName="gap-3 pt-3"
          contentContainerStyle={{ paddingBottom: bottom + 18 }}
        >
          {problem ? (
            <Notice
              tone="error"
              message={problem}
              action={{ label: "Try again", onPress: () => void load() }}
              className="mx-3"
            />
          ) : null}
          {refused ? <Notice tone="error" message={refused} className="mx-3" /> : null}
          {teams.length ? null : (
            <EmptyState
              title="No teams yet"
              action={{ label: "New team", onPress: () => navigation.navigate("NewTeam") }}
            />
          )}
          <RowGroup>
            {teams.filter(isActive).map(row)}
            <GroupRow
              icon={Tag}
              label="Labels"
              onPress={() => navigation.navigate("Labels", { spaceId })}
            />
          </RowGroup>
          {away.length ? (
            <View>
              <SectionHeading title="Archived" />
              <RowGroup>{away.map(row)}</RowGroup>
            </View>
          ) : null}
        </ScrollView>
      )}
    </View>
  );
}
