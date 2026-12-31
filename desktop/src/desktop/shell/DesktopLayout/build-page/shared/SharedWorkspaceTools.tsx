import { useState, type ReactNode } from "react";
import { FolderSearch } from "lucide-react";
import {
  Button,
  EmptyState,
  ErrorState,
  notify,
  PaneLoading,
  Surface,
  Text,
} from "@misty-ui/desktop";
import { sidePanelWidened, useSidePanel, WorkspaceToolsContext } from "@/features/agents";
import { useWorkspaceViewShown } from "@/features/app-windows";
import { checkoutChanged, useCheckoutUpdates } from "@/shared/lib/checkoutUpdates";
import type { SharedWorkspace } from "@misty/work/spaces/sharedWorkspaces";
import { useFileCommands } from "@/desktop/shell/DesktopLayout/build-page/workspaces/files/useFileCommands";
import { useWatchedCheckout } from "@/desktop/shell/DesktopLayout/build-page/workspaces/files/watchCheckout";
import { useWorkspaceFileTarget } from "@/desktop/shell/DesktopLayout/build-page/workspaces/files/workspaceFileTarget";
import { useVerifiedFolder } from "@/desktop/shell/DesktopLayout/build-page/workspaces/workspaceFolder";
import { WorkspaceChangesPane } from "@/desktop/shell/DesktopLayout/build-page/workspaces/WorkspaceChangesPane";
import { WorkspaceFilesPane } from "@/desktop/shell/DesktopLayout/build-page/workspaces/WorkspaceFilesPane";
import { nativeProblem, sharedHere } from "./sharedNative";

const nothing = () => {};

/** What someone types here goes out by itself before their next turn. This sends it now. */
function TypedEdits({
  workspace,
  folder,
  blocked,
}: {
  workspace: SharedWorkspace;
  folder: string;
  blocked: boolean;
}) {
  const [busy, setBusy] = useState(false);
  const send = async () => {
    setBusy(true);
    try {
      const { saved, problem } = await sharedHere.saveEdits(workspace);
      if (problem) notify({ tone: "error", message: problem });
      else if (!saved) notify({ message: "There is nothing to send" });
      checkoutChanged(folder);
    } catch (error) {
      notify({ tone: "error", message: nativeProblem(error).line });
    } finally {
      setBusy(false);
    }
  };
  return (
    <Surface
      tone="card"
      edge="hairline"
      radius="lg"
      className="m-3 flex shrink-0 items-center justify-between gap-3 px-3 py-2"
    >
      <Text size="control" tone="muted" wrap>
        What you type here is sent under your own name before your next message runs.
      </Text>
      <Button disabled={busy || blocked} onClick={() => void send()}>
        Send now
      </Button>
    </Surface>
  );
}

/** Files and changes of the shared checkout on this computer, in the Toolkit beside the chat. */
export function SharedWorkspaceTools({
  account,
  scope,
  tabId,
  workspace,
  path,
  readOnly,
  running,
  onReview,
  children,
}: {
  account: string;
  scope: string;
  tabId: string;
  workspace: SharedWorkspace;
  /** The shared checkout, once the project is here. */
  path: string | undefined;
  readOnly: boolean;
  /** This person's own agent is changing these files right now. */
  running: boolean;
  /** Prefills the shared composer with a file review note, or null when read-only. */
  onReview: ((prompt: string) => void) | null;
  children: ReactNode;
}) {
  const verified = useVerifiedFolder(account, path);
  const { folder, refresh } = verified;
  useCheckoutUpdates(path ?? "", refresh);
  useWatchedCheckout(account, path, folder?.path);
  const id = `shared-${workspace.id}`;
  const explorer = useWorkspaceFileTarget(scope, id, account, folder?.path, tabId, (action) => {
    if (action === "review") useSidePanel.getState().open("changes");
  });
  const shown = useWorkspaceViewShown();
  const widened = useSidePanel(sidePanelWidened);
  const commandsRef = useFileCommands(
    explorer,
    Boolean(folder?.git),
    !shown || verified.busy,
    nothing,
  );
  const missing = (what: string) =>
    path && verified.busy ? (
      <PaneLoading label="Checking the folder" />
    ) : path && verified.error ? (
      <ErrorState
        title={`Couldn’t open its ${what}`}
        line={verified.error}
        action={{ label: "Try again", onClick: refresh }}
      />
    ) : (
      <EmptyState
        explain
        icon={FolderSearch}
        title={`Its ${what} aren’t on this computer`}
        line={
          workspace.archived_at
            ? "This workspace is archived."
            : "Join with this computer to get the project."
        }
      />
    );
  const stacked = !widened;
  return (
    <WorkspaceToolsContext
      value={{
        files: {
          render: (paneTabId) =>
            folder ? (
              <WorkspaceFilesPane
                paneTabId={paneTabId}
                explorer={explorer}
                folder={folder}
                commandsRef={commandsRef}
                scope={scope}
                workspaceId={id}
                account={account}
                name={workspace.name}
                stacked={stacked}
                onReview={readOnly ? null : onReview}
              />
            ) : (
              missing("files")
            ),
        },
        changes: {
          render: (paneTabId) =>
            folder && path ? (
              <div className="flex h-full min-h-0 flex-col">
                {readOnly ? null : (
                  <TypedEdits workspace={workspace} folder={path} blocked={running} />
                )}
                <div className="min-h-0 flex-1">
                  <WorkspaceChangesPane
                    paneTabId={paneTabId}
                    checkout={path}
                    folder={folder}
                    project={undefined}
                    spaceId={workspace.space_id}
                    account={account}
                    stacked={stacked}
                  />
                </div>
              </div>
            ) : (
              missing("changes")
            ),
        },
      }}
    >
      {children}
    </WorkspaceToolsContext>
  );
}
