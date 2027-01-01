import { Bot, Clock, CornerDownRight, Folder, GitBranch, Monitor, WifiOff } from "lucide-react";
import { HoverCardRow, HoverCardTitle, StateMark } from "@misty-ui/desktop";
import type { UnifiedSessionStatus } from "@features/agents/sessions";
import type { BuildThread } from "./buildThreads";
import { getLocalRepositories, repositoryNameFromPath } from "./repositoryRegistry";
import { threadAgentNames } from "./workspaces/WorkspaceEngineIcon";

const time: Intl.DateTimeFormatOptions = { hour: "numeric", minute: "2-digit" };

/** "1:07 AM" today, "yesterday, 1:07 AM", then the date, with its year once that isn't this one. */
function updatedAt(at: number, now = new Date()): string {
  const date = new Date(at);
  const clock = date.toLocaleTimeString(undefined, time);
  if (date.toDateString() === now.toDateString()) return clock;
  const yesterday = new Date(now);
  yesterday.setDate(now.getDate() - 1);
  if (date.toDateString() === yesterday.toDateString()) return `yesterday, ${clock}`;
  if (date.getFullYear() === now.getFullYear())
    return `${date.toLocaleDateString(undefined, { month: "short", day: "numeric" })}, ${clock}`;
  return date.toLocaleDateString(undefined, { month: "short", day: "numeric", year: "numeric" });
}

function folderNameOf(thread: BuildThread, scope?: string): string {
  const here = scope
    ? getLocalRepositories(scope).find((repo) => repo.id === thread.folderId)
    : undefined;
  return here?.name ?? thread.folderName ?? repositoryNameFromPath(thread.folderPath);
}

/** What a thread's row in Build's sidebar has no room for, in the card beside it. */
export function BuildThreadCard({
  scope,
  thread,
  status,
  startedAgent,
  offline = false,
  offlineName,
}: {
  scope?: string;
  thread: BuildThread;
  status: UnifiedSessionStatus;
  /** The card is about an agent this thread started, by its name. */
  startedAgent?: string;
  offline?: boolean;
  offlineName?: string;
}) {
  const computer = offline
    ? `${offlineName || "Its computer"} is offline`
    : thread.remoteOnly
      ? thread.hostDeviceName
      : thread.deviceName;
  const agents = startedAgent ? undefined : threadAgentNames(thread);
  return (
    <>
      <HoverCardTitle>{startedAgent ?? thread.title}</HoverCardTitle>
      {startedAgent ? (
        <HoverCardRow icon={<CornerDownRight />}>{`Started by ${thread.title}`}</HoverCardRow>
      ) : null}
      <HoverCardRow icon={<Folder />}>{folderNameOf(thread, scope)}</HoverCardRow>
      {agents ? <HoverCardRow icon={<Bot />}>{agents}</HoverCardRow> : null}
      {thread.worktreeBranch ? (
        <HoverCardRow icon={<GitBranch />}>{thread.worktreeBranch}</HoverCardRow>
      ) : null}
      {computer ? (
        <HoverCardRow icon={offline ? <WifiOff /> : <Monitor />}>{computer}</HoverCardRow>
      ) : null}
      {startedAgent ? null : (
        <HoverCardRow icon={<Clock />}>{`Updated ${updatedAt(thread.updatedAt)}`}</HoverCardRow>
      )}
      {status === "idle" ? null : (
        <HoverCardRow icon={<StateMark kind={status === "working" ? "working" : "waiting"} />}>
          {status === "working" ? "Working" : "Waiting for you"}
        </HoverCardRow>
      )}
    </>
  );
}
