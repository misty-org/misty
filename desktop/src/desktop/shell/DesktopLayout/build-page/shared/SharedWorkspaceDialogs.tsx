import { useState } from "react";
import {
  Button,
  ConfirmDeleteDialog,
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  RenameItemDialog,
  RowGroup,
  SettingsRow,
  Switch,
} from "@misty-ui/desktop";
import { useAuth } from "@/features/account";
import type { WorkspaceView } from "@/features/app-windows";
import { useSpacesStore, useWindowSpace } from "@/features/spaces";
import { openWorkPage } from "@/desktop/shell/DesktopLayout/navbar/spaceNavigation";
import {
  memberOf,
  readSteps,
  writeSteps,
  type SharedWorkspace,
} from "@misty/work/spaces/sharedWorkspaces";
import { SetupStepsField } from "./SetupStepsField";
import { SharedAccessDialog } from "./SharedAccessDialog";
import { SharedTransferDialog } from "./SharedTransferDialog";
import { ShareWorkspaceDialog } from "./ShareWorkspaceDialog";
import {
  changeSharedWorkspace,
  leaveSharedWorkspace,
  useSharedDialogs,
  type SharedAction,
} from "./sharedActions";
import { sharedWorkspacesAPI } from "./sharedApi";
import { sharedHere } from "./sharedNative";
import { sharedWorkspacePath } from "./sharedRoute";
import { keepSharedWorkspace, useSharedWorkspaces } from "./useSharedWorkspaces";

/** Changing the steps asks everyone to look at them and run them again, so it waits for the button. */
function SetupStepsDialog({ workspace, onClose }: { workspace: SharedWorkspace; onClose(): void }) {
  const before = writeSteps(workspace.setup);
  const [text, setText] = useState(before);
  const { steps, wrong } = readSteps(text);
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent size="md">
        <DialogHeader>
          <DialogTitle>Setup steps</DialogTitle>
          <DialogDescription>
            When they change, everyone looks at them and runs them again before their next message.
          </DialogDescription>
        </DialogHeader>
        <DialogBody>
          <SetupStepsField value={text} onChange={setText} />
        </DialogBody>
        <DialogFooter>
          <Button variant="secondary" onClick={onClose}>
            Cancel
          </Button>
          <Button
            variant="primary"
            disabled={Boolean(wrong) || writeSteps(steps) === before}
            onClick={() => {
              void changeSharedWorkspace(workspace, { setup: steps });
              onClose();
            }}
          >
            Change
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

function LeaveDialog({
  account,
  userId,
  workspace,
  onClose,
}: {
  account: string;
  userId: string;
  workspace: SharedWorkspace;
  onClose(): void;
}) {
  const [deleteFiles, setDeleteFiles] = useState(false);
  const here = sharedHere.available() && Boolean(memberOf(workspace, userId)?.project_ready);
  return (
    <ConfirmDeleteDialog
      open
      onOpenChange={(open) => !open && onClose()}
      title={`Leave “${workspace.name}”?`}
      what="Your waiting messages leave the queue, and what you wrote stays. You can join again later."
      confirmLabel="Leave"
      onConfirm={async () => {
        await leaveSharedWorkspace(account, workspace, here && deleteFiles);
        onClose();
      }}
    >
      {here ? (
        <RowGroup>
          <SettingsRow
            label="Delete its folder from this computer"
            description="Files with work that wasn’t sent stay."
          >
            <Switch
              aria-label="Delete its folder from this computer"
              checked={deleteFiles}
              onCheckedChange={setDeleteFiles}
            />
          </SettingsRow>
        </RowGroup>
      ) : null}
    </ConfirmDeleteDialog>
  );
}

/** What a row of the workspace's menu opens. Joining opens in the workspace itself. */
export function SharedWorkspaceDialog({
  action,
  account,
  userId,
  workspace,
  onClose,
}: {
  action: Exclude<SharedAction, "join">;
  account: string;
  userId: string;
  workspace: SharedWorkspace;
  onClose(): void;
}) {
  const space = useSpacesStore((state) =>
    state.spaces.find((item) => item.id === workspace.space_id),
  );
  if (action === "access" && space)
    return <SharedAccessDialog space={space} workspace={workspace} onClose={onClose} />;
  if (action === "transfer" && space)
    return (
      <SharedTransferDialog space={space} workspace={workspace} userId={userId} onClose={onClose} />
    );
  if (action === "setup") return <SetupStepsDialog workspace={workspace} onClose={onClose} />;
  if (action === "leave")
    return (
      <LeaveDialog account={account} userId={userId} workspace={workspace} onClose={onClose} />
    );
  return (
    <RenameItemDialog
      title="Rename workspace"
      confirmLabel="Rename"
      initialName={workspace.name}
      onConfirm={async (name) =>
        keepSharedWorkspace(
          await sharedWorkspacesAPI.change(workspace.space_id, workspace.id, { name }),
        )
      }
      onClose={onClose}
    />
  );
}

/** The dialogs that Work's sidebar opens for shared workspaces. */
export function SharedWorkspaceDialogs({
  account,
  scope,
  onOpen,
}: {
  account: string;
  scope: string;
  onOpen(view: WorkspaceView): void;
}) {
  const space = useWindowSpace();
  const userId = useAuth().user?.id ?? "";
  const { share, act } = useSharedDialogs();
  const { workspaces } = useSharedWorkspaces(space?.id);
  const workspace = act ? workspaces.find((item) => item.id === act.workspaceId) : undefined;
  if (share && space)
    return (
      <ShareWorkspaceDialog
        account={account}
        scope={scope}
        space={space}
        start={share}
        onClose={() => useSharedDialogs.setState({ share: null })}
        onShared={(made) => {
          openWorkPage(sharedWorkspacePath(made.space_id, made.id), onOpen);
          useSharedDialogs.setState({
            share: null,
            act: { workspaceId: made.id, action: "join" },
          });
        }}
      />
    );
  if (!act || !workspace || act.action === "join") return null;
  return (
    <SharedWorkspaceDialog
      key={`${workspace.id}:${act.action}`}
      action={act.action}
      account={account}
      userId={userId}
      workspace={workspace}
      onClose={() => useSharedDialogs.setState({ act: null })}
    />
  );
}
