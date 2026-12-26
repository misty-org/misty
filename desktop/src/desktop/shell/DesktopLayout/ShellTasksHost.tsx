import { SpaceSwitcher } from "./SpaceSwitcher";
import type { WorkbenchItem } from "@misty/ui";
import { useSpacesStore } from "@/features/spaces";
import { UnifiedTasksPage } from "@/features/spaces/space_screens";
import { pageContextKey, updatePageSpaceContext, usePageSpaceContext } from "./page_space_context";
import { useNavigationOwner } from "./shell_modes";

export function ShellTasksHost({
  onExternalIssues,
  workspaceFor,
  startRepositoryWorkspace,
}: {
  onExternalIssues?(): void;
  startRepositoryWorkspace?: Parameters<typeof UnifiedTasksPage>[0]["startRepositoryWorkspace"];
  workspaceFor?(task: {
    id: string;
    teamId: string;
    key: string;
    title: string;
  }): WorkbenchItem["workspace"];
}) {
  const { account, profile, windowId } = useNavigationOwner();
  const pageContext = usePageSpaceContext();
  const contextKey = account ? pageContextKey(account, profile, windowId) : "";

  // Tasks opens in the Space it was last in. Until it has one, that is the Space the chats are in.
  const spaces = useSpacesStore((state) => state.spaces);
  const held = (id: string | null) => spaces.find((space) => space.id === id)?.id;
  const context =
    held(pageContext.tasksContext) ?? held(pageContext.chatsSpaceId) ?? spaces[0]?.id ?? null;
  const selectContext = (next: string) => {
    if (contextKey) updatePageSpaceContext(contextKey, { tasksContext: next });
  };

  return (
    <UnifiedTasksPage
      context={context}
      onSpace={selectContext}
      spacePicker={
        <SpaceSwitcher
          isolated
          value={context}
          onSelect={(id) => {
            if (id) selectContext(id);
          }}
        />
      }
      onExternalIssues={onExternalIssues}
      workspaceFor={workspaceFor}
      startRepositoryWorkspace={startRepositoryWorkspace}
    />
  );
}
