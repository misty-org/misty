import { useEffect, useRef, type ReactNode } from "react";
import { useLocation } from "react-router-dom";
import { EmptyState, FramedBar, PaneLoading } from "@misty/ui";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { TasksPage, type TasksPageProps } from "./TasksPage";

/** The Tasks page of the Space the person picked. */
export function UnifiedTasksPage({
  context,
  onSpace,
  spacePicker,
  ...page
}: Omit<TasksPageProps, "space" | "initialSearch"> & {
  /** The Space's ID, or the first Space where that one is gone. */
  context: string | null;
  /** Opens another Space, for a link that leads into it. */
  onSpace?(spaceId: string): void;
}) {
  const spaces = useSpacesStore((state) => state.spaces);
  const ready = useSpacesStore((state) => state.snapshotReady);
  const location = useLocation();
  const linked = new URLSearchParams(location.search).get("space");
  const asked = spaces.some((space) => space.id === linked) ? linked : null;
  // A link leads into its Space once. After that the picker says which one it is.
  const followed = useRef<string>(undefined);
  const follows = asked !== null && asked !== context && followed.current !== location.key;
  useEffect(() => {
    if (!asked) return;
    followed.current = location.key;
    if (asked !== context) onSpace?.(asked);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [asked, location.key]);
  const space = spaces.find((item) => item.id === (follows ? asked : context)) ?? spaces[0];
  return (
    <div className="flex h-full min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
      {space ? (
        <TasksPage key={space.id} {...page} space={space} spacePicker={spacePicker} />
      ) : (
        <>
          <FramedBar start={spacePicker as ReactNode} />
          {ready ? <EmptyState title="No Spaces yet" /> : <PaneLoading label="Loading tasks" />}
        </>
      )}
    </div>
  );
}
