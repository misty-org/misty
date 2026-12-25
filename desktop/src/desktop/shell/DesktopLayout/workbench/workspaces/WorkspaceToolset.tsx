import type { ComponentProps, ReactNode } from "react";
import type { WorkspaceEntry } from "@misty/ui";
import type { WorkspaceTools } from "@/features/agents";
import { SimulatorSection } from "@/features/devices/hub";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { WorkspaceChangesPane } from "./WorkspaceChangesPane";
import { UnlinkedFolder, WorkspaceFilesPane } from "./WorkspaceFilesPane";
import type { useVerifiedFolder } from "./workspace_folder";

type FilesPane = ComponentProps<typeof WorkspaceFilesPane>;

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
  simulatorActive,
  preview,
  onEditWorkspace,
  terminal,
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
  simulatorActive: boolean;
  preview: ReactNode;
  onEditWorkspace(): void;
  /** Only read in the app, which is where a terminal can run. */
  terminal(): NonNullable<WorkspaceTools["terminal"]>;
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
      />
    );
  };
  return {
    files: { render: files },
    changes: { render: changes },
    ...(hasTauriInternals() ? { terminal: terminal() } : {}),
    ...(preview ? { ports: { render: () => preview } } : {}),
    ...(hasTauriInternals()
      ? {
          simulator: {
            render: () => (
              <SimulatorSection
                simulator={{ workspaceName: entry.name, active: simulatorActive }}
              />
            ),
          },
        }
      : {}),
  };
}
