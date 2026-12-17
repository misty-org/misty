import type { PointerEvent } from "react";
import {
  ArrowRight,
  ArrowUpRight,
  Brain,
  FileText,
  Globe,
  GripHorizontal,
  Plug,
  Presentation,
  ScrollText,
  Table,
  X,
} from "lucide-react";
import { IconButton, Input, ListRow, RowTools, Surface, Text, ThreadRow, cn } from "@misty/ui";
import { AgentAvatar, usePersonalAgentsStore, type KeptTerminal } from "@/features/agents";
import type { SpaceConversation } from "@/features/spaces/api/dto/entities";
import { shortRepoName } from "@/features/spaces/tasks/project_repository_store";
import type { SpaceProject } from "@/features/spaces/tasks/task_types";
import { requestOpenRoute } from "@/shared/lib/open_route";
import type { SpaceHub, SpaceHubMemory } from "./hub_api";
import type { HubThreadRow } from "./hub_live";
import { spriteByShape } from "./hub_sprites";
import type { HubPaneItem } from "./hub_workspaces";
import { HubComputers } from "./HubComputers";
import { PANE_ICONS } from "./HubControlBar";
import { HubTerminalPane } from "./HubTerminalPane";

interface TileProps {
  pane: HubPaneItem;
  title: string;
  focused: boolean;
  dragging: boolean;
  dropTarget: boolean;
  hasBackdrop: boolean;
  onFocusPane(): void;
  onDragPane(event: PointerEvent<HTMLElement>): void;
  onExpand(): void;
  onClose?: () => void;
  spaceId: string;
  hub: SpaceHub;
  terminalScope: string;
  terminals: KeptTerminal[];
  onTerminalsChanged(): void;
  agentChannels: SpaceConversation[];
  allThreads: HubThreadRow[];
  needsYouThreads: HubThreadRow[];
  recentThreads: HubThreadRow[];
  onOpenThread(thread: HubThreadRow): void;
  onOpenChannel(channel: SpaceConversation): void;
  projects: SpaceProject[];
  memories: SpaceHubMemory[];
  liveCount: number;
  askDraft: string;
  onAskChange(draft: string): void;
}

function skillIcon(id: string) {
  const key = id.toLowerCase();
  if (key.includes("doc")) return FileText;
  if (key.includes("sheet")) return Table;
  if (key.includes("slide")) return Presentation;
  if (key.includes("research") || key.includes("web")) return Globe;
  return ScrollText;
}

function formatSkillLabel(id: string): string {
  const clean = id.replace(/[_-]+/g, " ").trim();
  return clean ? clean.charAt(0).toUpperCase() + clean.slice(1) : id;
}

function TileContent(props: TileProps) {
  const { pane, hub, spaceId, agentChannels, projects, memories, askDraft, liveCount } = props;
  const personalAgents = usePersonalAgentsStore((state) => state.agents);
  const agentOf = (id?: string | null) => personalAgents.find((agent) => agent.id === id);
  const empty = (text: string) => (
    <Text wrap size="meta" tone="muted">
      {text}
    </Text>
  );
  switch (pane.kind) {
    case "terminal":
      return (
        <HubTerminalPane
          scope={props.terminalScope}
          paneKey={pane.key}
          conversationId={hub.conversation_id}
          initialTerminalId={pane.terminalId}
          initialFolder={pane.folder}
          terminals={props.terminals}
          onTerminalsChanged={props.onTerminalsChanged}
          onClosePane={props.onClose}
        />
      );
    case "devices":
      return <HubComputers spaceId={spaceId} channels={agentChannels} threads={props.allThreads} />;
    case "orchestrator":
      return (
        <div className="flex min-h-full min-w-0 flex-col justify-between gap-3">
          <div className="flex min-w-0 items-start gap-3">
            <img
              src={spriteByShape[hub.appearance?.shape ?? "cloud"]}
              alt=""
              className="size-9 shrink-0 object-contain"
            />
            <div className="min-w-0 flex-1">
              <Text as="p" size="control" tone="bright" weight="medium">
                {props.title}
              </Text>
              <Text as="p" size="meta" tone="muted" wrap>
                {liveCount > 0
                  ? `${liveCount} active run${liveCount === 1 ? "" : "s"} in this Space.`
                  : "Ready to coordinate your agents, devices, and workspace."}
              </Text>
            </div>
          </div>
          <form
            className="flex min-w-0 items-center gap-1"
            onSubmit={(event) => {
              event.preventDefault();
              if (askDraft.trim()) props.onExpand();
            }}
          >
            <Input
              type="text"
              value={askDraft}
              onChange={(event) => props.onAskChange(event.target.value)}
              placeholder={`Ask ${props.title}…`}
              aria-label={`Ask ${props.title}`}
              className="min-w-0 flex-1"
            />
            <IconButton
              type="submit"
              label="Continue in chat"
              disabled={!askDraft.trim()}
              variant={askDraft.trim() ? "primary" : "quiet"}
            >
              <ArrowRight />
            </IconButton>
          </form>
        </div>
      );
    case "projects":
      return projects.length
        ? projects.slice(0, 6).map((project) => (
            <ListRow
              key={project.id}
              label={project.name}
              description={
                project.repository_url ? shortRepoName(project.repository_url) : undefined
              }
              trailing={
                <Text size="meta" tone="muted" className="tabular-nums">
                  {project.done_count}/{project.task_count}
                </Text>
              }
              onOpen={() =>
                requestOpenRoute(
                  `/spaces/${encodeURIComponent(spaceId)}/tasks/${encodeURIComponent(project.id)}`,
                )
              }
            />
          ))
        : empty("No projects in this Space yet");
    case "agents":
      return agentChannels.length
        ? agentChannels.slice(0, 5).map((channel) => {
            const agent = agentOf(channel.agent_id);
            return (
              <ThreadRow
                key={channel.id}
                face={<AgentAvatar agent={agent} face />}
                title={channel.title || agent?.name || "Agent"}
                onOpen={() => props.onOpenChannel(channel)}
              />
            );
          })
        : empty("No agents in this Space");
    case "needs_you":
    case "recent": {
      const waiting = pane.kind === "needs_you";
      const threads = waiting ? props.needsYouThreads : props.recentThreads;
      return threads.length
        ? threads
            .slice(0, 4)
            .map((thread) => (
              <ThreadRow
                key={thread.id}
                face={<AgentAvatar agent={agentOf(thread.agent_id)} face />}
                title={thread.title || "Untitled thread"}
                state={waiting ? "waiting" : undefined}
                onOpen={() => props.onOpenThread(thread)}
              />
            ))
        : empty(waiting ? "Nothing waiting on you" : "No recent activity today");
    }
    case "connectors":
      return (
        <ListRow leading={Plug} label="Connect apps and MCP servers" onOpen={props.onExpand} />
      );
    case "skills":
      return hub.skills?.length
        ? hub.skills
            .slice(0, 4)
            .map((skill) => (
              <ListRow
                key={skill}
                leading={skillIcon(skill)}
                label={formatSkillLabel(skill)}
                onOpen={props.onExpand}
              />
            ))
        : empty("No skills configured");
    case "memory":
      return memories.length
        ? memories
            .slice(0, 4)
            .map((memory) => (
              <ListRow
                key={memory.id}
                leading={Brain}
                label={memory.title}
                onOpen={props.onExpand}
              />
            ))
        : empty("No memories saved yet");
  }
}

export function HubTile(props: TileProps) {
  const { pane, title, focused, onClose, onExpand, onFocusPane } = props;
  const terminal = pane.kind === "terminal";
  const Icon = PANE_ICONS[pane.kind];
  return (
    <Surface
      as="section"
      data-hub-pane={pane.key}
      aria-label={title}
      tone={props.dropTarget ? "drop" : props.hasBackdrop ? "workspace" : "page"}
      className={cn(
        "flex h-full min-h-0 min-w-0 flex-1 flex-col overflow-hidden",
        props.dragging && "opacity-35",
      )}
      onPointerDown={onFocusPane}
      onFocusCapture={onFocusPane}
    >
      <header
        className="@container flex h-8 min-w-0 shrink-0 cursor-grab select-none items-center gap-2 px-2 active:cursor-grabbing"
        onPointerDown={props.onDragPane}
      >
        <Text
          as="h2"
          bare
          size="meta"
          tone={focused ? "bright" : "muted"}
          weight="medium"
          className="flex min-w-0 flex-1 items-center gap-1.5"
        >
          <Icon aria-hidden className="shrink-0" />
          <Text size="meta" tone={focused ? "bright" : "muted"} weight="medium">
            {title}
          </Text>
        </Text>
        <GripHorizontal aria-hidden className="hidden shrink-0 opacity-50 @xs:block" />
        <RowTools>
          {!terminal && (
            <IconButton label={`Expand ${title}`} onClick={onExpand}>
              <ArrowUpRight />
            </IconButton>
          )}
          {onClose && (
            <IconButton label={`Close ${title}`} onClick={onClose}>
              <X />
            </IconButton>
          )}
        </RowTools>
      </header>
      <div
        className={cn(
          "min-h-0 min-w-0 flex-1",
          terminal ? "flex flex-col overflow-hidden" : "misty-scrollbar-stable overflow-y-auto p-3",
        )}
      >
        <TileContent {...props} />
      </div>
    </Surface>
  );
}
