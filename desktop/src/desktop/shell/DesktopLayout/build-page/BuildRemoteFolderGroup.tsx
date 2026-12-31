import { memo, useState, type ComponentProps } from "react";
import { Folder, FolderOpen, WifiOff } from "lucide-react";
import {
  NavBranch,
  NavRowEnd,
  NavRowFold,
  NavRowLabel,
  Pressable,
  RowItem,
  Text,
  Tooltip,
  NavGroupHeading,
} from "@misty-ui/desktop";
import type { OpenPlace } from "@/desktop/shell/DesktopLayout/navbar/spaceNavigation";
import type { UnifiedSessionStatus } from "@/features/sessions";
import type { BuildThread } from "./buildThreads";
import { BuildThreadRow, StatusDot } from "./BuildThreadRow";

export interface RemoteBuildFolderGroupData {
  key: string;
  folderId: string;
  folderName: string;
  hostDeviceId: string;
  hostDeviceName: string;
  offline: boolean;
  threads: BuildThread[];
}

/**
 * Displays Build threads synced from another computer whose folder isn't registered locally.
 * When that computer is offline, rows show a clear offline indicator and open read-only
 * from the last server-synced turns.
 */
export const BuildRemoteFolderGroup = memo(function BuildRemoteFolderGroup({
  group,
  activeThreadId,
  statusByThread,
  onOpenThread,
  onSplitThread,
  onRenameThread,
  onArchiveThread,
  onDeleteThread,
}: {
  group: RemoteBuildFolderGroupData;
  activeThreadId?: string;
  statusByThread: Readonly<Record<string, UnifiedSessionStatus>>;
  onOpenThread(thread: BuildThread): void;
  onSplitThread(thread: BuildThread, place: OpenPlace): void;
  onRenameThread(thread: BuildThread): void;
  onArchiveThread(thread: BuildThread): void;
  onDeleteThread(thread: BuildThread): void;
}) {
  const [open, setOpen] = useState(true);

  let folderStatus: UnifiedSessionStatus = "idle";
  for (const thread of group.threads) {
    const status = statusByThread[thread.id] ?? "idle";
    if (status === "needs_you") {
      folderStatus = "needs_you";
      break;
    }
    if (status === "working") folderStatus = "working";
  }

  return (
    <div className="flex flex-col" data-remote-build-folder={group.key}>
      <RowItem hover="row" tone="chrome" className="group/nav-row">
        <Pressable
          type="button"
          className="flex min-w-0 items-center gap-(--ui-row-gap) self-stretch text-left text-control after:absolute after:inset-0 after:rounded-md after:content-['']"
          onClick={() => {
            const first = group.threads[0];
            if (first) onOpenThread(first);
            else setOpen((prev) => !prev);
          }}
          aria-label={
            group.offline
              ? `${group.folderName}, ${group.hostDeviceName} offline`
              : `${group.folderName}, ${group.hostDeviceName}`
          }
        >
          <span className="flex shrink-0 items-center justify-center">
            {open ? <FolderOpen /> : <Folder />}
          </span>
          <NavRowLabel bright className="min-w-0 font-medium">
            {group.folderName}
          </NavRowLabel>
        </Pressable>
        <NavRowFold name={group.folderName} open={open} onToggle={() => setOpen((prev) => !prev)} />
        <NavRowEnd>
          <Text as="span" bare size="micro" tone="muted" className="shrink-0">
            {group.hostDeviceName}
          </Text>
          {group.offline ? (
            <Tooltip content={`${group.hostDeviceName} is offline — reading last synced copy`}>
              <span
                className="flex shrink-0 items-center text-tone-amber"
                aria-label={`${group.hostDeviceName} offline`}
              >
                <WifiOff />
              </span>
            </Tooltip>
          ) : null}
          {!open && <StatusDot status={folderStatus} />}
        </NavRowEnd>
      </RowItem>
      {open && group.threads.length > 0 ? (
        <NavBranch under="glyph">
          {group.threads.map((thread) => (
            <BuildThreadRow
              key={thread.id}
              thread={thread}
              status={statusByThread[thread.id] ?? "idle"}
              active={thread.id === activeThreadId}
              hostOffline={group.offline}
              hostOfflineName={group.hostDeviceName}
              onSelect={() => onOpenThread(thread)}
              onSplit={(place) => onSplitThread(thread, place)}
              onRename={() => onRenameThread(thread)}
              onArchive={() => onArchiveThread(thread)}
              onDelete={() => onDeleteThread(thread)}
            />
          ))}
        </NavBranch>
      ) : null}
    </div>
  );
});

/** The chats of this person's other computers, by the folder they are in there. */
export function OtherComputers({
  groups,
  ...rows
}: {
  groups: readonly RemoteBuildFolderGroupData[];
} & Omit<ComponentProps<typeof BuildRemoteFolderGroup>, "group">) {
  return (
    <section aria-label="Other computers" className="flex flex-col pt-2">
      <NavGroupHeading
        name="Other computers"
        count={groups.reduce((sum, g) => sum + g.threads.length, 0)}
        className="px-(--ui-row-inset) opacity-70"
      />
      {groups.map((group) => (
        <BuildRemoteFolderGroup key={group.key} group={group} {...rows} />
      ))}
    </section>
  );
}
