import { EmptyState, PaneLoading } from "@misty-ui/desktop";
import { useSpacesStore } from "@/features/spaces/list/useSpacesStore";
import type { Space } from "@/features/spaces/api/dto/core";
import { TasksPage, type TasksPageProps } from "./TasksPage";

/** The Tasks page of the Space that is open. */
export function UnifiedTasksPage({
  space,
  ...page
}: Omit<TasksPageProps, "space" | "initialSearch"> & { space?: Space }) {
  const ready = useSpacesStore((state) => state.snapshotReady);
  return (
    <div className="flex h-full min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
      {space ? (
        <TasksPage key={space.id} {...page} space={space} />
      ) : ready ? (
        <EmptyState title="No Spaces yet" />
      ) : (
        <PaneLoading label="Loading tasks" />
      )}
    </div>
  );
}
