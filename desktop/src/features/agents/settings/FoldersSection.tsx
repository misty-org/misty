import { Fragment, useState } from "react";
import { FolderPlus } from "lucide-react";
import { Button, ErrorState, PaneLoading, useNotice } from "@misty/ui";
import { refreshWatchedCachedResources, useCachedResource } from "@/api/cache/cached_resource";
import { GiveFolderDialog } from "@/features/agents/grants/GiveFolderDialog";
import { folderName, messageOf } from "@/features/agents/grants/folder_words";
import { disk, type FolderAccess, type FolderAllowed } from "@/features/files";
import { DesktopSettingsRow as Row, useSettingsSectionAction } from "@/features/settings";
import { DropdownControl } from "@/features/settings/SettingsControls";
import { pickPaths } from "@/shared/lib/file_pick";
import { liveAgentName } from "@/shared/lib/live_agents_port";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { LinkedFolders } from "./LinkedFolders";

const allowedLabels: Record<FolderAllowed, string> = {
  change: "Read and change",
  ask: "Read, ask to change",
  read: "Read, never change",
  never_change: "Ask to read, never change",
  nothing: "Not allowed",
};

const choices = (current: FolderAllowed) =>
  (Object.keys(allowedLabels) as FolderAllowed[])
    .filter((allowed) => allowed !== "never_change" || allowed === current)
    .map((value) => ({ value, label: allowedLabels[value] }));

const keyOf = (folder: FolderAccess) =>
  [folder.agentId, folder.computer ?? "", folder.path].join("\n");

function byAgent(folders: FolderAccess[]) {
  const agents = new Map<string, FolderAccess[]>();
  for (const folder of folders)
    agents.set(folder.agentId, [...(agents.get(folder.agentId) ?? []), folder]);
  return [...agents]
    .map(([id, own]) => ({ id, name: liveAgentName(id) || "An agent that was removed", own }))
    .sort((a, b) => a.name.localeCompare(b.name));
}

/** Every answer about agents and folders. Settings shows it under Agents and under Files. */
export function FoldersSection() {
  const native = hasTauriInternals();
  const listing = useCachedResource(native ? "agents/folder-grants:access" : null, () =>
    disk.folderAccess(),
  );
  const [adding, setAdding] = useState<string | null>(null);
  const [working, setWorking] = useState("");
  const [error, setError] = useState("");
  useNotice(Boolean(error), { message: error, tone: "error", onDismiss: () => setError("") });
  const reload = () => refreshWatchedCachedResources("agents/folder-grants:");
  const add = async () => {
    try {
      const [path] = await pickPaths({ folders: true, title: "Add a folder" });
      if (path) setAdding(path);
    } catch {
      setError("The folder couldn't be picked. Try again.");
    }
  };
  useSettingsSectionAction(
    native
      ? { label: "Add folder", icon: FolderPlus, showLabel: true, onSelect: () => void add() }
      : undefined,
  );
  if (!native) return null;
  if (listing.loading && !listing.data) return <PaneLoading label="Folders" inline />;
  if (listing.error && !listing.data)
    return (
      <ErrorState
        inline
        title="The folders couldn't be loaded"
        line={messageOf(listing.error, "Try again.")}
        action={{ label: "Try again", variant: "secondary", onClick: () => void reload() }}
      />
    );
  const change = async (folder: FolderAccess, work: () => Promise<void>, fallback: string) => {
    setWorking(keyOf(folder));
    setError("");
    try {
      await work();
    } catch (cause) {
      setError(messageOf(cause, fallback));
    }
    await reload();
    setWorking("");
  };
  const agents = byAgent(listing.data ?? []);
  return (
    <>
      <Row
        label={agents.length ? "Folders agents asked for" : "No folders yet"}
        description={
          agents.length
            ? "Taking a folder back stops the agent if it is working."
            : "When an agent asks for a folder, your answer shows here."
        }
      >
        {null}
      </Row>
      {agents.map(({ id, name, own }) => (
        <Fragment key={id}>
          <Row label={name}>{null}</Row>
          {own.map((folder) => (
            <Row
              key={keyOf(folder)}
              indent
              label={folderName(folder.path)}
              description={
                folder.computer
                  ? `${folder.path} on ${folder.computerName || "another computer"}`
                  : folder.path
              }
            >
              {folder.computer ? (
                allowedLabels[folder.allowed]
              ) : (
                <DropdownControl
                  label={`What ${name} can do in ${folderName(folder.path)}`}
                  value={folder.allowed}
                  options={choices(folder.allowed)}
                  disabled={Boolean(working)}
                  onValueChange={(allowed) =>
                    void change(
                      folder,
                      () => disk.setFolderAccess(folder, allowed as FolderAllowed),
                      "The access couldn't be changed. Try again.",
                    )
                  }
                />
              )}
              <Button
                aria-label={`Remove ${folderName(folder.path)} from ${name}`}
                disabled={Boolean(working)}
                onClick={() =>
                  void change(
                    folder,
                    () => disk.removeFolderAccess(folder),
                    "The folder couldn't be removed. Try again.",
                  )
                }
              >
                Remove
              </Button>
            </Row>
          ))}
        </Fragment>
      ))}
      <LinkedFolders />
      {adding ? (
        <GiveFolderDialog
          path={adding}
          onClose={() => setAdding(null)}
          onGiven={() => void reload()}
        />
      ) : null}
    </>
  );
}
