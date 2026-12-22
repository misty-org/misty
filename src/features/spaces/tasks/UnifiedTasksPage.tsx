import type { ReactNode } from "react";
import { EmptyState, FramedBar, PaneLoading, type WorkbenchItem } from "@misty/ui";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import type { StartRepositoryWorkspace } from "./ProjectRepositoryViews";
import { TasksPage } from "./TasksPage";
import { WorkbenchTasksPage } from "./WorkbenchTasksPage";

export function UnifiedTasksPage({
  context,
  spacePicker,
  onExternalIssues,
  startRepositoryWorkspace,
  workspaceFor,
}: {
  context: string;
  spacePicker: ReactNode;
  onOpenWork?: () => void;
  onExternalIssues?(): void;
  startRepositoryWorkspace?: StartRepositoryWorkspace;
  workspaceFor?(task: {
    id: string;
    projectId: string;
    key: string;
    title: string;
  }): WorkbenchItem["workspace"];
}) {
  const spaces = useSpacesStore((s) => s.spaces);
  const ready = useSpacesStore((s) => s.snapshotReady);

  // "all" / "issues" / "prs" renders global WorkbenchTasksPage (All Spaces + Issues & PRs)
  const isGlobalAll = !context || context === "all" || context === "agents";
  if (isGlobalAll) {
    return (
      <div className="flex h-full min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
        <FramedBar start={spacePicker} />
        <div className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
          <WorkbenchTasksPage
            spaceId={spaces[0]?.id ?? ""}
            onExternalIssues={onExternalIssues}
            workspaceFor={workspaceFor}
            startRepositoryWorkspace={startRepositoryWorkspace}
          />
        </div>
      </div>
    );
  }

  const selectedSpace = spaces.find((s) => s.id === context) ?? spaces[0];
  if (selectedSpace) {
    return (
      <div className="flex h-full min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
        <TasksPage
          key={selectedSpace.id}
          spaceId={selectedSpace.id}
          space={selectedSpace}
          spacePicker={spacePicker}
        />
      </div>
    );
  }

  return (
    <div className="flex h-full min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
      <FramedBar start={spacePicker} />
      <div className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
        {!ready ? <PaneLoading label="Loading tasks" /> : <EmptyState title="No Spaces yet" />}
      </div>
    </div>
  );
}
