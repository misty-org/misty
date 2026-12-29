import { useState } from "react";
import { FolderOpen, SquareArrowOutUpRight, Wrench } from "lucide-react";
import { ChannelHeader, MenuItem, MenuSeparator, notify, type ActionBarItem } from "@misty/ui";
import { chatToolInfo, sidePanelShown, useSidePanel } from "@/features/agents";
import { useFavoriteEditor } from "@/features/agents/project_repository";
import { spaceWindow } from "@/features/app-windows";
import { parseRemoteFolder } from "@misty/work/project/remote_folder";
import { archiveBuildThread, updateBuildThread, type BuildThread } from "./build_threads";
import { BuildThreadItems } from "./BuildSidebarRows";
import { DeleteBuildThreadDialog, RenameBuildItemDialog } from "./BuildThreadDialogs";
import { CloseSplit } from "./CloseSplit";
import { failureText, revealWorktree } from "./worktrees";

/**
 * A thread's header: its name with a ⋯ of what can be done to it, and at the end the icons that open
 * its Overview and Toolkit. The sidebar already says where it is.
 */
export function useBuildThreadHeader({
  account,
  scope,
  thread,
  folder,
  editorFolder,
  tabId,
}: {
  account: string;
  scope: string;
  thread: BuildThread;
  /** Where the thread works. */
  folder?: string;
  editorFolder?: string;
  tabId?: string;
}) {
  const sideShown = useSidePanel(sidePanelShown);
  const overviewOpen = useSidePanel((state) => state.activity);

  const editor = useFavoriteEditor({
    account,
    space: spaceWindow().spaceId,
    scope: editorFolder ? JSON.stringify([scope, thread.id, editorFolder]) : "",
    focused: () => !!editorFolder,
    current: () => !!editorFolder,
    resolve: async () => editorFolder ?? "",
  });

  const [renaming, setRenaming] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const local = Boolean(folder) && !parseRemoteFolder(folder);
  const showFolder = () => {
    if (!folder) return;
    revealWorktree(account, folder).catch((error: unknown) =>
      notify({ tone: "error", message: failureText(error) }),
    );
  };

  const actions: ActionBarItem[] = [
    {
      id: "activity",
      icon: chatToolInfo.activity.icon,
      label: chatToolInfo.activity.name,
      priority: 4,
      pressed: overviewOpen,
      onSelect: () => useSidePanel.getState().toggleActivity(),
    },
  ];
  // An open Toolkit has this button in its own bar.
  if (!sideShown || overviewOpen)
    actions.push({
      id: "tools",
      icon: Wrench,
      label: "Toolkit",
      priority: 3,
      pressed: false,
      onSelect: () => useSidePanel.getState().togglePanel(),
    });

  const header = (
    <ChannelHeader
      name={thread.title}
      menu={
        <>
          {local ? (
            <>
              {editorFolder ? (
                <MenuItem
                  icon={SquareArrowOutUpRight}
                  label="Open in editor"
                  onSelect={() => void editor.begin()}
                />
              ) : null}
              <MenuItem icon={FolderOpen} label="Show in folder" onSelect={showFolder} />
              <MenuSeparator />
            </>
          ) : null}
          <BuildThreadItems
            onRename={() => setRenaming(true)}
            onArchive={() => archiveBuildThread(scope, thread.id)}
            onDelete={() => setDeleting(true)}
          />
        </>
      }
      actions={actions}
      end={<CloseSplit tabId={tabId} />}
    />
  );

  const dialogs = (
    <>
      {editor.dialog}
      <RenameBuildItemDialog
        open={renaming}
        title="Rename thread"
        initialValue={thread.title}
        onClose={() => setRenaming(false)}
        onSave={(title) => updateBuildThread(scope, thread.id, { title, customTitle: true }, false)}
      />
      <DeleteBuildThreadDialog
        account={account}
        scope={scope}
        thread={deleting ? thread : null}
        onClose={() => setDeleting(false)}
      />
    </>
  );

  return { header, dialogs };
}
