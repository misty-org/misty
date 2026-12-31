import { type DragEvent, useState } from "react";
import { Eye, FolderGit2, Users } from "lucide-react";
import { NavGroupHeading, NavList, NavRow, NavRowLabel, Text, notify } from "@misty-ui/desktop";
import type { SpaceProject } from "@misty/work/tasks/projectTypes";
import type { WorkspaceView } from "@/features/app-windows";
import type { useWindowSpace } from "@/features/spaces";
import { invoke } from "@/native/invoke";
import { lazyPart } from "@/shared/lib/LazyPart";
import { openWorkPage } from "@/desktop/shell/DesktopLayout/navbar/spaceNavigation";
import type { BuildThread } from "./buildThreads";
import { admitLocalFolder } from "./RepositoryTreeSection";
import {
  addLocalRepository,
  updateLocalRepository,
  type LocalRepositoryEntry,
} from "./repositoryRegistry";
import { StartFromIssue } from "./review/StartFromIssue";
import { StartFromPullRequestDialog } from "./review/StartFromPullRequestDialog";
import { failureText, revealWorktree } from "./worktrees";

const SharedWorkspaceDialogs = lazyPart(() =>
  import("./shared/SharedWorkspaceDialogs").then((module) => module.SharedWorkspaceDialogs),
);
const RemoteFolderDialog = lazyPart(() =>
  import("./workspaces/RemoteFolderDialog").then((m) => m.RemoteFolderDialog),
);

export function BuildSidebarOverlays({
  account,
  scope,
  startFrom,
  issueFor,
  onCloseStartFrom,
  onCloseIssueFor,
  onStartedThread,
  onOpen,
}: {
  account: string;
  scope: string;
  startFrom?: LocalRepositoryEntry;
  issueFor?: LocalRepositoryEntry;
  onCloseStartFrom(): void;
  onCloseIssueFor(): void;
  onStartedThread(thread: BuildThread): void;
  onOpen(view: WorkspaceView): void;
}) {
  return (
    <>
      <SharedWorkspaceDialogs account={account} scope={scope} onOpen={onOpen} />
      <RemoteFolderDialog account={account} />
      {startFrom ? (
        <StartFromPullRequestDialog
          open
          account={account}
          scope={scope}
          repo={startFrom}
          onClose={onCloseStartFrom}
          onStarted={onStartedThread}
        />
      ) : null}
      {issueFor ? (
        <StartFromIssue
          account={account}
          scope={scope}
          folder={issueFor.path}
          onClose={onCloseIssueFor}
        />
      ) : null}
    </>
  );
}

export function hostTagOf(hostId: string, devices: readonly { id: string; name: string }[]) {
  if (hostId === "local") return undefined;
  const id = hostId.slice(hostId.indexOf(":") + 1);
  if (hostId.startsWith("ssh:")) return id;
  return devices.find((device) => device.id === id)?.name || "Remote";
}

export function admitDroppedFolders(
  event: DragEvent<HTMLDivElement>,
  account: string,
  scope: string,
  onFirst: (repo: LocalRepositoryEntry) => void,
) {
  const files = Array.from(event.dataTransfer?.files ?? []) as Array<File & { path?: string }>;
  const droppedPaths = files
    .map((file) => file.path?.trim())
    .filter((path): path is string => Boolean(path));
  if (!droppedPaths.length) {
    const text = event.dataTransfer?.getData("text/plain")?.trim();
    if (text && (text.startsWith("/") || text.startsWith("~/"))) droppedPaths.push(text);
  }
  if (!droppedPaths.length) return;
  event.preventDefault();
  void Promise.all(droppedPaths.map((path) => admitLocalFolder(account, scope, path))).then(
    (added) => {
      const first = added.find((entry): entry is LocalRepositoryEntry => Boolean(entry));
      if (first) onFirst(first);
    },
  );
}

export async function visitLocalFolder(account: string, path: string) {
  try {
    await revealWorktree(account, path);
  } catch (error) {
    notify({ tone: "error", message: failureText(error) });
  }
}
import type { useSharedRows } from "./shared/SharedRows";
import {
  SpaceIncomingTransfersBanner,
  type useIncomingSpaceTransfers,
} from "./shared/SharedTransferBanner";
import { sharedWorkspacePath } from "./shared/sharedRoute";
import type { useSharedBuildChats } from "./shared/sharedBuildChatStore";

/** The chats other people let this person read or work in. */
export function SharedWithMeChats({
  chats,
  activeId,
  onOpen,
}: {
  chats: ReturnType<typeof useSharedBuildChats>["chats"];
  activeId?: string;
  onOpen(sessionId: string): void;
}) {
  return (
    <section aria-label="Shared with me" className="flex flex-col pt-2">
      <NavGroupHeading
        name="Shared with me"
        count={chats.length}
        className="px-(--ui-row-inset) opacity-70"
      />
      <NavList>
        {chats.map((chat) => {
          const current = activeId === chat.session_id;
          return (
            <NavRow
              key={chat.session_id}
              hover="fill"
              current={current}
              className="min-w-0 justify-start"
              onClick={() => onOpen(chat.session_id)}
            >
              {chat.level === "work" ? <Users aria-hidden="true" /> : <Eye aria-hidden="true" />}
              <NavRowLabel bright={current} className="min-w-0 flex-1">
                {chat.title}
              </NavRowLabel>
              <Text size="caption" tone="muted" className="shrink-0">
                {chat.handed ? `From ${chat.owner_name}` : chat.owner_name}
              </Text>
            </NavRow>
          );
        })}
      </NavList>
    </section>
  );
}

/** The Space's shared workspaces, and the ones someone wants to hand over. */
export function SharedWorkspaceRows({
  account,
  space,
  rows,
  transfers,
  onReload,
  onOpen,
}: {
  account: string;
  space: ReturnType<typeof useWindowSpace>;
  rows: ReturnType<typeof useSharedRows>["rows"];
  transfers: ReturnType<typeof useIncomingSpaceTransfers>["transfers"];
  onReload: ReturnType<typeof useIncomingSpaceTransfers>["reload"];
  onOpen(view: WorkspaceView): void;
}) {
  return (
    <section aria-label="Shared" className="flex flex-col pt-2">
      <NavGroupHeading
        name="Shared"
        count={rows.length + transfers.length}
        className="px-(--ui-row-inset) opacity-70"
      />
      <SpaceIncomingTransfersBanner
        compact
        space={space}
        userId={account}
        transfers={transfers}
        onReload={onReload}
        onAccepted={(workspace) =>
          openWorkPage(sharedWorkspacePath(workspace.space_id, workspace.id), onOpen)
        }
      />
      {rows.length > 0 ? (
        <NavList>
          {rows.map((row) => (
            <NavRow
              key={row.id}
              hover="fill"
              current={row.current}
              className="min-w-0 justify-start"
              onClick={row.onOpen}
            >
              {row.icon ? <span className="flex shrink-0">{row.icon}</span> : null}
              <NavRowLabel bright={row.current} className="min-w-0 flex-1">
                {row.title}
              </NavRowLabel>
              {row.trailingBadge}
            </NavRow>
          ))}
        </NavList>
      ) : null}
    </section>
  );
}

/** Active-Space repo-linked projects not yet cloned on this computer. */
export function UnclonedSpaceProjects({
  account,
  scope,
  spaceId,
  spaceName,
  projects,
  onCloned,
}: {
  account: string;
  scope: string;
  spaceId: string;
  spaceName: string;
  projects: readonly SpaceProject[];
  onCloned(repo: LocalRepositoryEntry): void;
}) {
  const [cloningId, setCloningId] = useState<string | null>(null);

  const cloneProject = async (project: SpaceProject) => {
    if (!project.repository_url || cloningId) return;
    setCloningId(project.id);
    try {
      const made = await invoke<{ path: string } | null>("repository_clone", {
        account,
        url: project.repository_url,
      });
      const added = made?.path
        ? addLocalRepository(scope, {
            path: made.path,
            name: project.name,
            isGit: true,
            spaceId: null,
          })
        : undefined;
      if (added) {
        updateLocalRepository(scope, added.id, {
          linkedSpaceProjects: { ...(added.linkedSpaceProjects ?? {}), [spaceId]: project.id },
        });
        onCloned(added);
      }
    } catch (cause) {
      notify({ message: failureText(cause), tone: "error" });
    } finally {
      setCloningId(null);
    }
  };

  return (
    <section aria-label={`${spaceName} projects`} className="flex flex-col pt-2">
      <NavGroupHeading
        name={spaceName}
        count={projects.length}
        className="px-(--ui-row-inset) opacity-70"
      />
      <NavList>
        {projects.map((project) => (
          <NavRow
            key={project.id}
            hover="fill"
            className="min-w-0 justify-start"
            disabled={cloningId === project.id}
            onClick={() => void cloneProject(project)}
          >
            <FolderGit2 aria-hidden="true" />
            <NavRowLabel className="min-w-0 flex-1">{project.name}</NavRowLabel>
            <Text size="caption" tone="muted" className="shrink-0">
              {cloningId === project.id ? "Cloning" : "Clone"}
            </Text>
          </NavRow>
        ))}
      </NavList>
    </section>
  );
}
