import { useCallback, useEffect, useMemo, useRef, useState, type PointerEvent } from "react";
import { Bot, BotMessageSquare, Eye, EyeOff, History, Plus, X } from "lucide-react";
import {
  AgentLogo,
  Command,
  CommandEmpty,
  CommandGroup,
  CommandInput,
  CommandItem,
  CommandList,
  ComposerDock,
  ComposerStatusRow,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  EmptyState,
  FramedBar,
  IconButton,
  MenuRadioGroup,
  MenuRadioItem,
  MenuTrigger,
  OverflowFadeText,
  PaneLoading,
  Popover,
  PopoverContent,
  PopoverTrigger,
  Surface,
  type ActionBarItem,
} from "@misty/ui";
import { engineName, hasChat } from "@misty/work/engines/engine_names";
import {
  useAgentAccountId,
  useDefaultEngine,
  type InstalledTerminalAgent,
} from "@/features/agents";
import { useSessionRegistry, type AgentSession } from "@/features/sessions";
import type { Space } from "@/features/spaces";
import { openHubSection } from "@/shared/lib/hub_route";
import {
  filesToSend,
  useChatFiles,
  wordsFor,
} from "@/desktop/shell/DesktopLayout/workbench/workspaces/chat_files";
import { registerNewChat } from "@/desktop/shell/DesktopLayout/workbench/workspaces/new_chat";
import { ThreadComposer } from "@/desktop/shell/DesktopLayout/workbench/workspaces/ThreadComposer";
import { useSessionDraft } from "@/desktop/shell/DesktopLayout/workbench/workspaces/use_session_draft";
import { availableExtraAgents } from "@/desktop/shell/DesktopLayout/workbench/workspaces/workspace_agent_catalog";
import { stageWorkspacePrompt } from "@/desktop/shell/DesktopLayout/workbench/workspaces/workspace_session_view";
import { WorkspaceSessionView } from "@/desktop/shell/DesktopLayout/workbench/workspaces/WorkspaceSessionView";
import {
  buildThreadRouteId,
  useBuildThreads,
} from "@/desktop/shell/DesktopLayout/workbench/build_threads";
import { useRepositoryRegistry } from "@/desktop/shell/DesktopLayout/workbench/repository_registry";
import type { RailSection } from "@/desktop/shell/DesktopLayout/use_shell_navigation";
import {
  readAnyPageContext,
  useAnyPageLabel,
  type PageContextInput,
} from "./any_page_context";
import {
  GLOBAL_PAGE_AGENT_DEFAULT_WIDTH,
  GLOBAL_PAGE_AGENT_MAX_WIDTH,
  GLOBAL_PAGE_AGENT_MIN_WIDTH,
  useGlobalPageAgent,
} from "./global_page_agent_store";

const MOST_LISTED = 30;
const cachedExtrasByScope = new Map<string, InstalledTerminalAgent[]>();

function globalPageWorkspaceId(account: string): string {
  return `page:global:${account}`;
}

function useGlobalPageChats(workspaceId: string): AgentSession[] {
  const sessions = useSessionRegistry((state) => state.sessionsById);
  return useMemo(
    () =>
      Object.values(sessions)
        .filter((chat) => chat.workspaceId === workspaceId && !chat.archived)
        .sort((a, b) => b.lastActivityAt - a.lastActivityAt),
    [sessions, workspaceId],
  );
}

function AnyPageNote({ context }: { context: PageContextInput }) {
  const label = useAnyPageLabel(context);
  const kept = useGlobalPageAgent((state) => state.kept);
  const toggleKept = useGlobalPageAgent((state) => state.toggleKept);
  return (
    <ComposerStatusRow
      icon={kept ? EyeOff : Eye}
      label={kept ? undefined : "Sees"}
      actions={
        <IconButton
          label={kept ? "Share this page" : "Stop sharing this page"}
          onClick={toggleKept}
        >
          {kept ? <Eye /> : <EyeOff />}
        </IconButton>
      }
    >
      {kept ? "This page isn’t shared" : label}
    </ComposerStatusRow>
  );
}

interface InstalledEngineChoice {
  id: string;
  name: string;
}

function NewGlobalPageChat({
  scope,
  account,
  spaceId,
  context,
  onStarted,
}: {
  scope: string;
  account: string;
  spaceId?: string;
  context: PageContextInput;
  onStarted(chat: string): void;
}) {
  const workspaceId = globalPageWorkspaceId(account);
  const { engine: usual, choices, ready, failed, retry } = useDefaultEngine();
  const [extras, setExtras] = useState<InstalledTerminalAgent[]>(
    () => cachedExtrasByScope.get(scope) ?? [],
  );
  const [picked, setPicked] = useState("");
  const [pickerOpen, setPickerOpen] = useState(false);
  const [draft, setDraft] = useSessionDraft("global-page-agent", workspaceId, "new");
  const { files, setFiles, composer: fileProps } = useChatFiles(
    "global-page-agent",
    workspaceId,
    "new",
  );
  const textareaRef = useRef<HTMLTextAreaElement | null>(null);

  useEffect(() => {
    let active = true;
    void availableExtraAgents(scope).then((found) => {
      cachedExtrasByScope.set(scope, found);
      if (active) setExtras(found);
    });
    return () => {
      active = false;
    };
  }, [scope]);

  const engines = useMemo<InstalledEngineChoice[]>(() => {
    const byId = new Map<string, InstalledEngineChoice>();
    for (const item of choices) {
      if (hasChat(item.id)) byId.set(item.id, { id: item.id, name: item.name });
    }
    for (const extra of extras) {
      if (hasChat(extra.id) && !byId.has(extra.id)) {
        byId.set(extra.id, { id: extra.id, name: engineName(extra.id) });
      }
    }
    return [...byId.values()];
  }, [choices, extras]);

  const engine =
    engines.find(({ id }) => id === picked) ??
    engines.find(({ id }) => id === usual?.id) ??
    engines[0];

  const pageLabel = useAnyPageLabel(context);

  if (!ready || failed) {
    return (
      <PaneLoading
        label="Looking for your agents"
        what="Agents"
        error={failed ? "Check your installed agents, then try again." : null}
        onRetry={retry}
      />
    );
  }

  if (!engine) {
    return (
      <EmptyState
        icon={Bot}
        title="Install an agent to begin"
        action={{ label: "Open Hub", onClick: () => openHubSection("engines-clis") }}
      />
    );
  }

  const submit = () => {
    const words = wordsFor(draft, files);
    if (!words) return;
    const chat = registerNewChat({
      account,
      workspaceId,
      workspaceName: pageLabel,
      agentName: engine.name,
      engine: engine.id,
      spaceId,
      working: true,
    });
    stageWorkspacePrompt(chat, words, filesToSend(files));
    setDraft("");
    setFiles([]);
    onStarted(chat);
  };

  const logo = <AgentLogo agent={engine.id} name={engine.name} />;
  const items: ActionBarItem[] = [
    {
      id: "agent",
      icon: logo,
      label: engine.name,
      priority: 10,
      shrink: true,
      render: (mode) => (
        <Popover open={pickerOpen} onOpenChange={setPickerOpen}>
          <PopoverTrigger asChild>
            <MenuTrigger
              kind="popover"
              label="Agent"
              value={engine.name}
              icon={logo}
              iconOnly={mode === "icon"}
              chevron={mode !== "icon"}
            />
          </PopoverTrigger>
          <PopoverContent align="start" side="top" size="sm" kind="list" data-misty-layer-portal>
            <Command>
              <CommandInput placeholder="Search agents…" />
              <CommandList>
                <CommandEmpty>No installed agents match.</CommandEmpty>
                <CommandGroup heading="Installed agents">
                  {engines.map((candidate) => (
                    <CommandItem
                      key={candidate.id}
                      value={candidate.id}
                      icon={<AgentLogo agent={candidate.id} name={candidate.name} />}
                      label={candidate.name}
                      keywords={[candidate.name, candidate.id]}
                      onSelect={() => {
                        setPicked(candidate.id);
                        setPickerOpen(false);
                      }}
                    />
                  ))}
                </CommandGroup>
              </CommandList>
            </Command>
          </PopoverContent>
        </Popover>
      ),
    },
  ];

  return (
    <div className="flex min-h-0 min-w-0 flex-1 flex-col">
      <div className="flex min-h-0 flex-1 overflow-y-auto">
        <EmptyState
          icon={BotMessageSquare}
          title="Ask any agent about this page"
          line="Automatically includes context from the page you’re viewing so you can test any agent anywhere in Misty."
        />
      </div>
      <ComposerDock column>
        <AnyPageNote context={context} />
        <ThreadComposer
          value={draft}
          setDraft={setDraft}
          {...fileProps}
          working={false}
          usage={{ conversationId: "", engine: engine.id }}
          textareaRef={textareaRef}
          onSubmit={submit}
          items={items}
          placeholder="Ask about this page…"
        />
      </ComposerDock>
    </div>
  );
}

/**
 * Persistent global right sidebar toggled from the bottom bar (`BotMessageSquare`) so you can test
 * any installed agent with automatic live context of whichever Misty page is currently open.
 */
export function GlobalPageAgentSidebar({
  scope,
  section,
  route,
  viewTitle,
  space,
}: {
  scope: string;
  section: RailSection;
  route: string;
  viewTitle?: string;
  space?: Space;
}) {
  const account = useAgentAccountId();
  const width = useGlobalPageAgent((state) => state.width);
  const setWidth = useGlobalPageAgent((state) => state.setWidth);
  const activeChatId = useGlobalPageAgent((state) => state.chat);
  const showChat = useGlobalPageAgent((state) => state.show);
  const close = useGlobalPageAgent((state) => state.setOpen);
  const [dragging, setDragging] = useState(false);

  const workspaceId = globalPageWorkspaceId(account);
  const chats = useGlobalPageChats(workspaceId);
  const chat = chats.find(({ sessionId }) => sessionId === activeChatId);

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
      const thread = threadId
        ? threadsRef.current.find((item) => item.id === threadId)
        : undefined;
      if (thread) {
        const folder = reposRef.current.find((repo) => repo.id === thread.folderId);
        const extraFacts = [
          ...(folder ? [{ label: "Folder", value: `${folder.name} (${folder.path})` }] : []),
          { label: "Checkout", value: thread.checkoutPath },
          ...(thread.worktreeBranch
            ? [{ label: "Branch", value: thread.worktreeBranch }]
            : []),
          ...(thread.engine ? [{ label: "Thread engine", value: engineName(thread.engine) }] : []),
        ];
        return { ...base, facts: [...base.facts, ...extraFacts] };
      }
    }
    return base;
  }, []);

  const pageLabel = useAnyPageLabel(pageContextInput);
  const pageProp = useMemo(
    () => ({
      note: <AnyPageNote context={pageContextInput} />,
      read: readContext,
    }),
    [pageContextInput, readContext],
  );

  // Active Build folder when on Build, so file/git tools also know the working directory if needed.
  const activeBuildFolder = useMemo(() => {
    if (section !== "work") return undefined;
    const threadId = buildThreadRouteId(route);
    const thread = threadId ? threads.find((item) => item.id === threadId) : undefined;
    return thread?.checkoutPath;
  }, [route, section, threads]);

  const startResize = (event: PointerEvent<HTMLDivElement>) => {
    if (event.button !== 0) return;
    event.preventDefault();
    const handle = event.currentTarget;
    const startX = event.clientX;
    const startWidth = width;
    let last = startWidth;
    let moved = false;
    handle.setPointerCapture(event.pointerId);
    handle.dataset.dragging = "";
    setDragging(true);
    const onMove = (next: globalThis.PointerEvent) => {
      const candidate = Math.round(
        Math.min(
          GLOBAL_PAGE_AGENT_MAX_WIDTH,
          Math.max(GLOBAL_PAGE_AGENT_MIN_WIDTH, startWidth - (next.clientX - startX)),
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
      aria-label="Page agent"
      data-slot="global-page-agent-sidebar"
      style={{ gridColumn: 3, gridRow: 3, width }}
      className={`flex h-full min-h-0 shrink-0 ${dragging ? "select-none" : ""}`}
    >
      <div
        role="separator"
        aria-orientation="vertical"
        aria-label="Resize page agent sidebar"
        aria-valuenow={Math.round(width)}
        aria-valuemin={GLOBAL_PAGE_AGENT_MIN_WIDTH}
        aria-valuemax={GLOBAL_PAGE_AGENT_MAX_WIDTH}
        tabIndex={0}
        className="relative z-(--stack-float) w-px shrink-0 cursor-col-resize touch-none bg-charcoal-border hover:bg-charcoal-border-strong focus-visible:bg-charcoal-border-strong data-[dragging]:bg-charcoal-border-strong before:absolute before:inset-y-0 before:-inset-x-1 before:content-['']"
        onPointerDown={startResize}
        onDoubleClick={() => setWidth(GLOBAL_PAGE_AGENT_DEFAULT_WIDTH, true)}
      />
      <Surface tone="page" className="flex h-full min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
        <FramedBar
          aria-label="Page agent"
          className="shrink-0 border-b border-charcoal-border"
          start={
            <span className="flex min-w-0 items-center gap-2">
              {chat?.provider ? (
                <span className="flex size-4 shrink-0 items-center justify-center">
                  <AgentLogo agent={chat.provider} />
                </span>
              ) : (
                <BotMessageSquare className="size-4 shrink-0 text-cream-muted" aria-hidden="true" />
              )}
              <OverflowFadeText>{chat?.agentName ?? "Page agent"}</OverflowFadeText>
            </span>
          }
        >
          <IconButton label="New chat" disabled={!chat} onClick={() => showChat(undefined)}>
            <Plus />
          </IconButton>
          <DropdownMenu>
            <DropdownMenuTrigger asChild>
              <IconButton label="Earlier chats" disabled={!chats.length}>
                <History />
              </IconButton>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end" data-misty-layer-portal>
              <MenuRadioGroup value={chat?.sessionId ?? ""} onValueChange={showChat}>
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
          <IconButton label="Close page agent" onClick={() => close(false)}>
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
              name={pageLabel}
              folder={activeBuildFolder}
              session={{
                title: chat.agentName,
                provider: chat.provider,
                target: chat.sessionId,
              }}
              page={pageProp}
            />
          ) : (
            <NewGlobalPageChat
              scope={scope}
              account={account}
              spaceId={space?.id}
              context={pageContextInput}
              onStarted={showChat}
            />
          )}
        </div>
      </Surface>
    </aside>
  );
}
