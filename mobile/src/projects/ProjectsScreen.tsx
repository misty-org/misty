import type { SpaceProject } from "@misty/work/tasks/task_types";
import { shortRepoName } from "@misty/work/tasks/project_source";
import { EmptyState, GroupRow, IconButton, Notice, PageHeader, PaneLoading, RowGroup, SectionHeading } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Plus, Tag } from "lucide-react-native";
import { useEffect } from "react";
import { ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useChats } from "@/model/chat_store";
import { isActive, useTasks } from "@/model/task_store";
import type { Pages } from "@/shell/pages";
import { ProjectMark } from "@/tasks/ProjectMark";

/** The projects of every Space, and those put away. */
export function ProjectsScreen({ navigation }: NativeStackScreenProps<Pages, "Projects">) {
  const { ready, problem, projects, load } = useTasks();
  const spaces = useChats((state) => state.spaces);
  const { bottom } = useSafeAreaInsets();
  useEffect(() => void load(), [load]);
  const row = (project: SpaceProject) => (
    <GroupRow
      key={project.id}
      face={<ProjectMark id={project.id} />}
      label={project.name}
      line={[project.key, shortRepoName(project.repository_url)].filter(Boolean).join(" · ")}
      lines={1}
      value={project.task_count ? `${project.done_count} of ${project.task_count} done` : undefined}
      onPress={() => navigation.navigate("Project", { id: project.id })}
    />
  );
  const away = projects.filter((project) => !isActive(project));
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader title="Projects" onBack={navigation.goBack} actions={<IconButton label="New project" icon={Plus} onPress={() => navigation.navigate("NewProject")} />} />
      {!ready ? (
        <PaneLoading label="Reading your projects" problem={problem} onRetry={() => void load()} />
      ) : (
        <ScrollView className="flex-1" contentContainerClassName="gap-3 pt-3" contentContainerStyle={{ paddingBottom: bottom + 18 }}>
          {problem ? <Notice tone="error" message={problem} action={{ label: "Try again", onPress: () => void load() }} className="mx-3" /> : null}
          {projects.length ? null : <EmptyState title="No projects yet" action={{ label: "New project", onPress: () => navigation.navigate("NewProject") }} />}
          {spaces.map((space) => {
            const inside = projects.filter((project) => project.space_id === space.id && isActive(project));
            return (
              <View key={space.id}>
                <SectionHeading title={space.name} />
                <RowGroup>
                  {inside.map(row)}
                  <GroupRow icon={Tag} label="Labels" onPress={() => navigation.navigate("Labels", { spaceId: space.id })} />
                </RowGroup>
              </View>
            );
          })}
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
