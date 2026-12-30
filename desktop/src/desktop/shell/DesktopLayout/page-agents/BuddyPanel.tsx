import { useCallback, useMemo, useRef, useState, type PointerEvent } from "react";
import { BotMessageSquare, History, Pencil, Plus, X } from "lucide-react";
import {
  AgentLogo,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  FramedBar,
  IconButton,
  MenuRadioGroup,
  MenuRadioItem,
  OverflowFadeText,
  RenameItemDialog,
  Surface,
  Text,
  cn,
} from "@misty/ui";
import { engineName } from "@misty/work/engines/engine_names";
import { useAgentAccountId } from "@/features/agents";
import {
  BuddyControls,
  renameBuddy,
  showBuddyChat,
  useBuddyName,
  useBuddyState,
} from "@/features/buddy";
import { useSessionRegistry, type AgentSession } from "@/features/sessions";
import type { Space } from "@/features/spaces";
import { WorkspaceSessionView } from "@/desktop/shell/DesktopLayout/build-page/workspaces/WorkspaceSessionView";
import {
  buildThreadRouteId,
  useBuildThreads,
} from "@/desktop/shell/DesktopLayout/build-page/build_threads";
import { useRepositoryRegistry } from "@/desktop/shell/DesktopLayout/build-page/repository_registry";
import type { RailSection } from "@/desktop/shell/DesktopLayout/navbar/use_shell_navigation";
import { readAnyPageContext, type PageContextInput } from "./any_page_context";
import { AnyPageNote } from "./AnyPageNote";
import {
  BUDDY_PANEL_DEFAULT_WIDTH,
  BUDDY_PANEL_MAX_WIDTH,
  BUDDY_PANEL_MIN_WIDTH,
  useBuddyPanel,
} from "./buddy_panel_store";
import { NewBuddyChat } from "./NewBuddyChat";
import { buddyWorkspaceId } from "./page_workspace";

const MOST_LISTED = 30;

function useBuddyChats(workspaceId: string): AgentSession[] {
  const sessions = useSessionRegistry((state) => state.sessionsById);
  return useMemo(
    () =>
      Object.values(sessions)
        .filter((chat) => chat.workspaceId === workspaceId && !chat.archived)
        .sort((a, b) => b.lastActivityAt - a.lastActivityAt),
    [sessions, workspaceId],
  );
}

/**
 * Buddy's home, one press away on every page. It floats in a frame of its own beside the page's
 * and belongs to no folder or workspace: its chats stay the same wherever the person goes, and it
 * is only told which page is open. What is asked on screen or by voice goes into the same chat, with
 * the same agent. Its voice and screen controls are in its header. The bottom bar opens and closes it.
 */
export function BuddyPanel({
  side,
  scope,
  section,
  route,
  viewTitle,
  space,
}: {
  /** The window edge the navigation is on. The panel stands on the other side of the page. */
  side: "left" | "right";
  scope: string;
  section: RailSection;
  route: string;
  viewTitle?: string;
  space?: Space;
}) {
  const account = useAgentAccountId();
  const width = useBuddyPanel((state) => state.width);
  const setWidth = useBuddyPanel((state) => state.setWidth);
  const close = useBuddyPanel((state) => state.setOpen);
  const buddyName = useBuddyName();
  const [renaming, setRenaming] = useState(false);
  const [dragging, setDragging] = useState(false);

  const workspaceId = buddyWorkspaceId(account);
  const chats = useBuddyChats(workspaceId);
  // The chat Buddy is in on screen too.
  const { chat: current } = useBuddyState().state;
  const chat = chats.find(({ sessionId }) => sessionId === current.id);
  const showChat = (id: string, engine?: string) =>
    showBuddyChat({
      account,
      id,
      engine: engine ?? chats.find(({ sessionId }) => sessionId === id)?.provider ?? "",
    });

  const threads = useBuildThreads(scope);
  const repos = useRepositoryRegistry(scope);

  const pageContextInput = useMemo<PageContextInput>(
    () => ({ section, route, viewTitle, scope, space }),
    [route, scope, section, space, viewTitle],
  );
  const contextRef = useRef(pageContextInput);
  contextRef.current = pageContextInput;

  const threadsRef = useRef(threads);
  threadsRef.current = threads;
  const reposRef = useRef(repos);
  reposRef.current = repos;

  const readContext = useCallback(async () => {
    const current = contextRef.current;
    const base = await readAnyPageContext(current);
    if (!base) return undefined;
    if (current.section === "work") {
      const threadId = buildThreadRouteId(current.route);
      const thread = threadId ? threadsRef.current.find((item) => item.id === threadId) : undefined;
      if (thread) {
        const folder = reposRef.current.find((repo) => repo.id === thread.folderId);
        const extraFacts = [
          ...(folder ? [{ label: "Folder", value: `${folder.name} (${folder.path})` }] : []),
          { label: "Checkout", value: thread.checkoutPath },
          ...(thread.worktreeBranch ? [{ label: "Branch", value: thread.worktreeBranch }] : []),
          ...(thread.engine ? [{ label: "Thread engine", value: engineName(thread.engine) }] : []),
        ];
        return { ...base, facts: [...base.facts, ...extraFacts] };
      }
    }
    return base;
  }, []);

  const pageProp = useMemo(
    () => ({
      note: <AnyPageNote context={pageContextInput} />,
      read: readContext,
      placeholder: `Ask ${buddyName} anything…`,
    }),
    [buddyName, pageContextInput, readContext],
  );

  const startResize = (event: PointerEvent<HTMLDivElement>) => {
    if (event.button !== 0) return;
    event.preventDefault();
    const handle = event.currentTarget;
    const startX = event.clientX;
    const startWidth = width;
    const wider = side === "right" ? 1 : -1;
    let last = startWidth;
    let moved = false;
    handle.setPointerCapture(event.pointerId);
    handle.dataset.dragging = "";
    setDragging(true);
    const onMove = (next: globalThis.PointerEvent) => {
      const candidate = Math.round(
        Math.min(
          BUDDY_PANEL_MAX_WIDTH,
          Math.max(BUDDY_PANEL_MIN_WIDTH, startWidth + (next.clientX - startX) * wider),
        ),
      );
      if (candidate === last && !moved) return;
      moved = true;
      last = candidate;
      setWidth(candidate, false);
    };
    const onEnd = () => {
      delete handle.dataset.dragging;
      handle.removeEventListener("pointermove", onMove);
      handle.removeEventListener("pointerup", onEnd);
      handle.removeEventListener("pointercancel", onEnd);
      handle.removeEventListener("lostpointercapture", onEnd);
      setDragging(false);
      if (moved) setWidth(last, true);
    };
    handle.addEventListener("pointermove", onMove);
    handle.addEventListener("pointerup", onEnd);
    handle.addEventListener("pointercancel", onEnd);
    handle.addEventListener("lostpointercapture", onEnd);
  };

  return (
    <aside
      aria-label={buddyName}
      data-slot="buddy-panel"
      style={{
        gridColumn: side === "right" ? 1 : 3,
        gridRow: 3,
        width: `calc(${width}px + var(--pane-seam-${side === "right" ? "left" : "right"}, 0px))`,
      }}
      className={cn(
        "relative flex h-full min-h-0 shrink-0 pt-[var(--pane-seam-top,0px)]",
        side === "right" ? "pl-[var(--pane-seam-left,0px)]" : "pr-[var(--pane-seam-right,0px)]",
        dragging && "select-none",
      )}
    >
      <div
        role="separator"
        aria-orientation="vertical"
        aria-label={`Resize ${buddyName}`}
        aria-valuenow={Math.round(width)}
        aria-valuemin={BUDDY_PANEL_MIN_WIDTH}
        aria-valuemax={BUDDY_PANEL_MAX_WIDTH}
        tabIndex={0}
        className={cn(
          // The gap is too thin to grab, so the handle reaches over the panel's edge, which shows it.
          "peer absolute inset-y-0 z-(--stack-float) w-2 cursor-col-resize touch-none outline-none",
          side === "right" ? "-right-(--shell-panel-gap)" : "-left-(--shell-panel-gap)",
        )}
        onPointerDown={startResize}
        onDoubleClick={() => setWidth(BUDDY_PANEL_DEFAULT_WIDTH, true)}
      />
      <Surface
        tone="page"
        edge="strong"
        className="flex h-full min-h-0 min-w-0 flex-1 flex-col overflow-hidden rounded-[var(--pane-radius,0.75rem)] peer-hover:border-[var(--workbench-section-divider)] peer-focus-visible:border-[var(--workbench-section-divider)] peer-data-[dragging]:border-[var(--workbench-section-divider)]"
      >
        <FramedBar
          aria-label={buddyName}
          className="shrink-0 border-b"
          start={
            <span className="flex min-w-0 items-center gap-2">
              {chat?.provider ? (
                <span className="flex size-4 shrink-0 items-center justify-center">
                  <AgentLogo agent={chat.provider} />
                </span>
              ) : (
                <Text bare tone="muted">
                  <BotMessageSquare aria-hidden="true" />
                </Text>
              )}
              <OverflowFadeText>{buddyName}</OverflowFadeText>
            </span>
          }
        >
          <IconButton label="New chat" disabled={!chat} onClick={() => showChat("")}>
            <Plus />
          </IconButton>
          <DropdownMenu>
            <DropdownMenuTrigger asChild>
              <IconButton label="Earlier chats" disabled={!chats.length}>
                <History />
              </IconButton>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end" data-misty-layer-portal>
              <MenuRadioGroup value={chat?.sessionId ?? ""} onValueChange={(id) => showChat(id)}>
                {chats.slice(0, MOST_LISTED).map(({ sessionId, agentName, provider }) => (
                  <MenuRadioItem
                    key={sessionId}
                    value={sessionId}
                    icon={provider ? <AgentLogo agent={provider} /> : undefined}
                    label={agentName}
                  />
                ))}
              </MenuRadioGroup>
            </DropdownMenuContent>
          </DropdownMenu>
          <IconButton label={`Rename ${buddyName}`} onClick={() => setRenaming(true)}>
            <Pencil />
          </IconButton>
          <BuddyControls />
          <IconButton label={`Close ${buddyName}`} onClick={() => close(false)}>
            <X />
          </IconButton>
        </FramedBar>

        <div className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
          {chat ? (
            <WorkspaceSessionView
              key={chat.sessionId}
              tabs={null}
              scope={scope}
              account={account}
              spaceId={space?.id}
              workspaceId={workspaceId}
              name={buddyName}
              session={{
                title: chat.agentName,
                provider: chat.provider,
                target: chat.sessionId,
              }}
              page={pageProp}
            />
          ) : (
            <NewBuddyChat
              scope={scope}
              account={account}
              spaceId={space?.id}
              context={pageContextInput}
              buddyName={buddyName}
              onStarted={showChat}
            />
          )}
        </div>
      </Surface>
      {renaming && (
        <RenameItemDialog
          key={buddyName}
          title={`Rename ${buddyName}`}
          fieldLabel="Name"
          initialName={buddyName}
          optional
          onConfirm={renameBuddy}
          onClose={() => setRenaming(false)}
        />
      )}
    </aside>
  );
}
