import type { ComponentProps, ReactNode } from "react";
import type { WorkspaceEntry } from "@misty-ui/desktop";
import type { WorkspaceTools } from "@features/agents";
import { PortsPane, type PortShellRef } from "@features/agents/toolHost";
import { SimulatorSection } from "@features/account/devices-ui/hub";
import { useWorkspaceViewFocused } from "@app/windows";
import { hasTauriInternals } from "@shared/platform/tauri";
import { WorkspaceChangesPane } from "./WorkspaceChangesPane";
import { UnlinkedFolder, WorkspaceFilesPane } from "./WorkspaceFilesPane";
import type { useVerifiedFolder } from "./workspaceFolder";

type FilesPane = ComponentProps<typeof WorkspaceFilesPane>;

function FocusedSimulator({ workspaceName }: { workspaceName: string }) {
  const active = useWorkspaceViewFocused();
  return <SimulatorSection simulator={{ workspaceName, active }} />;
}

/** The tools a workspace gives the Toolkit: its files, changes, terminal, ports and Simulator. */
export function workspaceToolset({
  entry,
  scope,
  account,
  spaceId,
  project,
  explorer,
  commandsRef,
  checkout,
  verified,
  stacked,
  preview,
  shells,
  onEditWorkspace,
  terminal,
  swarm,
}: {
  entry: WorkspaceEntry;
  scope: string;
  account: string;
  spaceId?: string;
  project: ComponentProps<typeof WorkspaceChangesPane>["project"];
  explorer: FilesPane["explorer"];
  commandsRef: FilesPane["commandsRef"];
  checkout: string | undefined;
  verified: ReturnType<typeof useVerifiedFolder>;
  stacked: boolean;
  preview: ReactNode;
  shells?: readonly PortShellRef[];
  onEditWorkspace(): void;
  /** Only read in the app, which is where a terminal can run. */
  terminal(): NonNullable<WorkspaceTools["terminal"]>;
  /** Only for a chat that belongs to a swarm. */
  swarm?(): ReactNode;
}): WorkspaceTools {
  const noFolder = (what: string) => (
    <UnlinkedFolder what={what} checking={verified.busy} onEdit={onEditWorkspace} />
  );
  const files = (paneTabId?: string) =>
    verified.folder ? (
      <WorkspaceFilesPane
        paneTabId={paneTabId}
        explorer={explorer}
        folder={verified.folder}
        commandsRef={commandsRef}
        scope={scope}
        workspaceId={entry.id}
        account={account}
        name={entry.name}
        stacked={stacked}
      />
    ) : (
      noFolder("files")
    );
  const changes = (paneTabId?: string) => {
    if (!checkout || !verified.folder) return noFolder("changes");
    return (
      <WorkspaceChangesPane
        paneTabId={paneTabId}
        checkout={checkout}
        folder={verified.folder}
        project={project}
        spaceId={spaceId}
        account={account}
        stacked={stacked}
        conversationId={entry.id}
      />
    );
  };
  return {
    files: { render: files },
    changes: { render: changes },
    ...(hasTauriInternals() ? { terminal: terminal() } : {}),
    ports: {
      render: () =>
        preview ?? <PortsPane conversationId={entry.id} modeScope={scope} shells={shells} />,
    },
    ...(swarm && hasTauriInternals() ? { swarm: { render: () => swarm() } } : {}),
    ...(hasTauriInternals()
      ? {
          simulator: {
            render: () => <FocusedSimulator workspaceName={entry.name} />,
          },
        }
      : {}),
  };
}
