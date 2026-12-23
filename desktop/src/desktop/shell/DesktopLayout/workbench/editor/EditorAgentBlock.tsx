import type { ReactNode, RefObject } from "react";
import type { ResourceSession, WorkspaceEntry } from "@misty/ui";
import { openSettings } from "@/features/settings";
import type { Space } from "@/features/spaces";
import { WorkspaceAgentChat } from "@/desktop/shell/DesktopLayout/workbench/workspaces/WorkspaceAgentChat";
import { WorkspaceChatTabs } from "@/desktop/shell/DesktopLayout/workbench/workspaces/WorkspaceChatTabs";
import { WorkspaceSessionView } from "@/desktop/shell/DesktopLayout/workbench/workspaces/WorkspaceSessionView";
import type { useChatDrafts } from "@/desktop/shell/DesktopLayout/workbench/workspaces/use_chat_drafts";
import type { useWorkspaceAgentLauncher } from "@/desktop/shell/DesktopLayout/workbench/workspaces/use_workspace_agent_launcher";
import { chatFolder } from "@/desktop/shell/DesktopLayout/workbench/workspaces/elsewhere/chat_folder";
import type { useVerifiedFolder } from "@/desktop/shell/DesktopLayout/workbench/workspaces/workspace_folder";
import {
  showWorkspaceSession,
  type WorkspaceSession,
} from "@/desktop/shell/DesktopLayout/workbench/workspaces/workspace_session_view";
import { isWorkspaceAgentSession } from "@/desktop/shell/DesktopLayout/workbench/workspaces/workspace_sessions";

export function EditorAgentBlock({
  scope,
  account,
  space,
  entry,
  folder,
  linked,
  verifiedBusy,
  sessions,
  live,
  chats,
  launcher,
  textareaRef,
  busy,
  overview,
  onLaunchSession,
  onEditWorkspace,
}: {
  scope: string;
  account: string;
  space?: Space;
  entry: WorkspaceEntry;
  folder: ReturnType<typeof useVerifiedFolder>["folder"];
  /** The same folder before it was opened. */
  linked: string | undefined;
  verifiedBusy: boolean;
  sessions: readonly ResourceSession[];
  live: WorkspaceSession | undefined;
  chats: ReturnType<typeof useChatDrafts>;
  launcher: ReturnType<typeof useWorkspaceAgentLauncher>;
  textareaRef: RefObject<HTMLTextAreaElement | null>;
  busy: boolean;
  /** What is running in the workspace, shown in the chat's Overview. */
  overview?: ReactNode;
  onLaunchSession(item: ResourceSession): void;
  onEditWorkspace(): void;
}) {
  const tabs = (
    <WorkspaceChatTabs
      scope={scope}
      workspaceId={entry.id}
      name={entry.name}
      sessions={sessions}
      active={live}
      chats={chats}
      focusComposer={() => requestAnimationFrame(() => textareaRef.current?.focus())}
      launcher={launcher}
      busy={busy || launcher.launching}
      onManageEngines={() => openSettings("engines-clis")}
      onSelect={(item) => {
        if (!isWorkspaceAgentSession(item)) return onLaunchSession(item);
        showWorkspaceSession(scope, entry.id, {
          kind: "agent",
          title: item.label || item.agent || "Agent",
          provider: item.agent || undefined,
          target: item.id,
          mode: "chat",
        });
      }}
    />
  );

  if (live) {
    return (
      <WorkspaceSessionView
        tabs={tabs}
        scope={scope}
        account={account}
        spaceId={space?.id}
        personalSpace={space?.is_personal}
        workspaceId={entry.id}
        name={entry.name}
        folder={chatFolder(folder, linked)}
        key={JSON.stringify([scope, entry.id, live.target])}
        session={{
          ...live,
          provider:
            live.provider || sessions.find((item) => item.id === live.target)?.agent || undefined,
        }}
        overview={overview}
      />
    );
  }

  return (
    <WorkspaceAgentChat
      tabs={tabs}
      textareaRef={textareaRef}
      key={chats.current?.id ?? "choose-engine"}
      prompt={chats.current?.prompt ?? ""}
      setPrompt={chats.setPrompt}
      selectedEngine={chats.current?.engine}
      onChooseEngine={chats.create}
      launcher={launcher}
      account={account}
      scope={scope}
      spaceId={space?.id}
      personalSpace={space?.is_personal}
      entry={entry}
      folder={folder}
      busy={busy}
      overview={overview}
      verifiedBusy={verifiedBusy}
      onEditWorkspace={onEditWorkspace}
      onManageEngines={() => openSettings("engines-clis")}
      onSessionStarted={() => chats.current && chats.remove(chats.current.id)}
    />
  );
}
