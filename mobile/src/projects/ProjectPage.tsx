import type { ProjectSetup, SpaceProject } from "@misty/work/tasks/task_types";
import { EmptyState, Notice, PageHeader, PaneLoading } from "@misty/ui-native";
import { useEffect, type ReactNode } from "react";
import { View } from "react-native";
import { useDoing } from "@/model/asked";
import { tasksApi, useProject, useSetup, useTasks } from "@/model/task_store";

/** A page about one project. What it showed last stays while the server is asked again. */
export function ProjectPage({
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
  actions?: (project: SpaceProject) => ReactNode;
  /** Why the last thing done here failed. */
  problem?: string;
  children: (project: SpaceProject, setup: ProjectSetup | undefined) => ReactNode;
}) {
  const project = useProject(id);
  const setup = useSetup(id);
  const { ready, problem: unread, load } = useTasks();
  useEffect(() => void load(), [load]);
  const wrong = problem ?? (project && unread);
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader title={title} line={project?.name} onBack={onBack} actions={project && actions?.(project)} />
      {wrong ? <Notice tone="error" message={wrong} action={problem ? undefined : { label: "Try again", onPress: () => void load() }} className="mx-3 mt-3" /> : null}
      {project ? children(project, setup) : ready && !unread ? <EmptyState title="This project is gone" /> : <PaneLoading label="Opening the project" problem={unread} onRetry={() => void load()} />}
    </View>
  );
}

type ProjectInput = Parameters<typeof tasksApi.updateProject>[2];
type SetupInput = Parameters<typeof tasksApi.updateSetup>[2];

/** Saves a project's fields and shows it as the server has it. */
export async function saveProject(project: SpaceProject, input: ProjectInput) {
  const saved = await tasksApi.updateProject(project.space_id, project.id, input);
  useTasks.setState(({ projects }) => ({ projects: projects.map((item) => (item.id === saved.id ? saved : item)) }));
  // A new key renames every task in it.
  if (saved.key !== project.key) await useTasks.getState().load();
}

/** Saves how a project is set up. */
export async function saveSetup(project: SpaceProject, input: SetupInput) {
  const saved = await tasksApi.updateSetup(project.space_id, project.id, input);
  useTasks.setState(({ setups }) => ({ setups: [...setups.filter((item) => item.project_id !== project.id), saved] }));
}

/** Changes a project from its rows, one thing at a time, and holds why the last change failed. */
export function useProjectChanges() {
  const { doing, problem, run } = useDoing();
  return {
    doing,
    problem,
    run,
    change: (what: string, project: SpaceProject, input: ProjectInput) => run(what, () => saveProject(project, input)),
    arrange: (what: string, project: SpaceProject, input: SetupInput) => run(what, () => saveSetup(project, input)),
  };
}
