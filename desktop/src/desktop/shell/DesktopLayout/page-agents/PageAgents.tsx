import { useMemo, type ReactNode } from "react";
import { History, Plus, X } from "lucide-react";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  FramedBar,
  FramedPage,
  IconButton,
  MenuRadioGroup,
  MenuRadioItem,
  OverflowFadeText,
} from "@misty-ui/desktop";
import { useAgentAccountId } from "@/features/agents";
import { useSessionRegistry, type AgentSession } from "@/features/sessions";
import { WorkspaceSessionView } from "@/desktop/shell/DesktopLayout/build-page/workspaces/WorkspaceSessionView";
import { NewPageChat } from "./NewPageChat";
import { PageNote } from "./PageNote";
import { usePageAgents } from "./pageAgentsStore";
import { readPage } from "./pageContext";
import { agentsPageName, pageWorkspaceId, type AgentsPage } from "./pageWorkspace";

const mostListed = 30;

function usePageChats(workspaceId: string): AgentSession[] {
  const sessions = useSessionRegistry((state) => state.sessionsById);
  return useMemo(
    () =>
      Object.values(sessions)
        .filter((chat) => chat.workspaceId === workspaceId && !chat.archived)
        .sort((a, b) => b.lastActivityAt - a.lastActivityAt),
    [sessions, workspaceId],
  );
}

/** A page of Misty with its agents beside it. They are told what the page shows with every message. */
export function PageAgents({
  page,
  scope,
  spaceId,
  children,
}: {
  page: AgentsPage;
  scope: string;
  spaceId?: string;
  children: ReactNode;
}) {
  const account = useAgentAccountId();
  const workspaceId = pageWorkspaceId(page, account);
  const panel = usePageAgents(page, account);
  const chats = usePageChats(workspaceId);
  const chat = chats.find(({ sessionId }) => sessionId === panel.chat);
  const context = useMemo(
    () => ({ note: <PageNote page={page} />, read: () => readPage(page) }),
    [page],
  );

  return (
    <FramedPage
      autoSaveId="page-agents"
      end={
        panel.open
          ? {
              id: page,
              label: "Resize the agents",
              width: 384,
              minWidth: 320,
              maxWidth: 640,
              narrow: "cover",
              onClose: panel.toggle,
              header: (
                <FramedBar
                  aria-label="Agents"
                  start={<OverflowFadeText>{chat?.agentName ?? "Agents"}</OverflowFadeText>}
                >
                  <IconButton
                    label="New chat"
                    disabled={!chat}
                    onClick={() => panel.show(undefined)}
                  >
                    <Plus />
                  </IconButton>
                  <DropdownMenu>
                    <DropdownMenuTrigger asChild>
                      <IconButton label="Earlier chats" disabled={!chats.length}>
                        <History />
                      </IconButton>
                    </DropdownMenuTrigger>
                    <DropdownMenuContent align="end">
                      <MenuRadioGroup value={chat?.sessionId ?? ""} onValueChange={panel.show}>
                        {chats.slice(0, mostListed).map(({ sessionId, agentName }) => (
                          <MenuRadioItem key={sessionId} value={sessionId} label={agentName} />
                        ))}
                      </MenuRadioGroup>
                    </DropdownMenuContent>
                  </DropdownMenu>
                  <IconButton label="Hide agents" onClick={panel.toggle}>
                    <X />
                  </IconButton>
                </FramedBar>
              ),
              content: chat ? (
                <WorkspaceSessionView
                  key={chat.sessionId}
                  tabs={null}
                  scope={scope}
                  account={account}
                  spaceId={spaceId}
                  workspaceId={workspaceId}
                  name={agentsPageName[page]}
                  session={{
                    title: chat.agentName,
                    provider: chat.provider,
                    target: chat.sessionId,
                  }}
                  page={context}
                />
              ) : (
                <NewPageChat
                  page={page}
                  account={account}
                  spaceId={spaceId}
                  onStarted={panel.show}
                />
              ),
            }
          : null
      }
    >
      <div className="flex min-h-0 min-w-0 flex-1 flex-col">{children}</div>
    </FramedPage>
  );
}
