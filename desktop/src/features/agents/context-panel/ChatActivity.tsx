import {
  Brain,
  Check,
  Circle,
  CircleDot,
  CircleSlash,
  Clock,
  Coins,
  FileDiff,
  FolderOpen,
  FolderPlus,
  Hourglass,
  MessagesSquare,
  Receipt,
  RefreshCw,
  SquareArrowOutUpRight,
  TimerReset,
  Upload,
  type LucideIcon,
} from "lucide-react";
import { Fragment, useMemo, useState, type ReactNode } from "react";
import {
  ActivityDetailsMenu,
  ActivityPanel,
  ActivityRow,
  ActivitySection,
  FramedBar,
  IconButton,
  MenuItem,
  notify,
  OverflowFadeText,
  spaceIcons,
  Text,
  ToolLines,
} from "@misty-ui/desktop";
import type { AgentProfile } from "@shared/schemas";
import { FileNameIcon } from "@features/files/access";
import { useShortcutLabel } from "@features/settings/shortcuts";
import { useChatMessages } from "@features/agents/conversations/state/chatMessages";
import type { EngineTodo } from "@misty/agent-kit/runs/invocationEventTypes";
import { filesAPI } from "./files/filesApi";
import {
  chatActivityAPI,
  useChatChanges,
  useChatOutputs,
  type ChatOutput,
  type ChatPlaceChanges,
} from "./chatActivityApi";
import { chatToolInfo } from "./chatToolsHelpers";
import { CoveringPanelClose } from "./CoveringPanelClose";
import { useRefreshOverview } from "./OverviewReads";
import { useSidePanel } from "./sidePanelStore";
import { useSavedOutput } from "./useSavedOutput";
import { useLatestTurn } from "./chatSession";
import { turnFacts, turnStats } from "@misty/agent-kit/conversation/chatUsage";
import { tookText } from "@misty/agent-kit/progress/stepView";
import { openFileTool, openTool } from "@features/agents/toolHost";
import { ContextSection, SessionSection } from "./ActivitySessionSections";
import { useChatFolder } from "@features/agents/shared-folders/chatFolder";

import { ActivityLoad } from "./ActivityLoad";
import {
  activityItems,
  defaultActivity,
  moveActivitySection,
  showActivitySection,
  useActivityLayout,
  type ActivityId,
} from "./activityDetails";
import { ChatGitRows } from "./ChatGitRows";
import { GrantMenu, addFolder, useFolderGrants } from "./AgentFolders";
import { threadFoldersPort } from "@shared/lib/threadFoldersPort";
export { useFolderGrants } from "./AgentFolders";

export const nameOf = (path: string) => path.split(/[\\/]/).filter(Boolean).pop() ?? path;

const SESSION_ID_FOLDER = /^sess_[a-zA-Z0-9_-]+$/;
const visibleFolderName = (path: string | undefined) => {
  if (!path) return undefined;
  const name = nameOf(path);
  return SESSION_ID_FOLDER.test(name) ? undefined : name;
};

const failed = (cause: unknown, fallback: string) =>
  notify({ message: cause instanceof Error ? cause.message : fallback, tone: "error" });

const todoIcons = {
  complete: Check,
  active: CircleDot,
  blocked: CircleSlash,
  dropped: CircleSlash,
  pending: Circle,
} as const;

const MOST_TASKS = 6;

function TasksSection({ todos }: { todos: EngineTodo[] }) {
  const done = todos.filter((todo) => todo.status === "complete").length;
  const shown = todos.slice(0, MOST_TASKS);
  return (
    <ActivitySection title="Tasks" subject={`${done}/${todos.length}`}>
      {shown.map((todo, index) => (
        <ActivityRow
          key={todo.id ?? index}
          icon={todoIcons[todo.status ?? "pending"]}
          label={todo.content}
        />
      ))}
      {todos.length > shown.length ? (
        <ActivityRow label={`${todos.length - shown.length} more`} />
      ) : null}
    </ActivitySection>
  );
}

function PlanSections() {
  const turn = useLatestTurn();
  return <>{turn?.todos.length ? <TasksSection todos={turn.todos} /> : null}</>;
}

const showChatFolder = (conversationId: string) =>
  void chatActivityAPI
    .showFolder(conversationId)
    .catch((cause: unknown) => failed(cause, "Couldn't show the folder."));

function EnvironmentSection({
  conversationId,
  agent,
  workingFolder,
}: {
  conversationId: string;
  agent: AgentProfile;
  workingFolder?: string;
}) {
  const { folder } = useChatFolder(conversationId);
  const effectiveFolder =
    workingFolder || (folder && !SESSION_ID_FOLDER.test(nameOf(folder)) ? folder : undefined);
  const grants = useFolderGrants(agent.id);
  const extraFolders = threadFoldersPort.maybe()?.getExtraFolders(conversationId) ?? [];
  const extraPaths = new Set(extraFolders.map((f) => f.checkoutPath));
  return (
    <ActivitySection title="Environment">
      <ActivityRow
        icon={FolderOpen}
        label="Folder"
        value={
          visibleFolderName(effectiveFolder) ? (
            <OverflowFadeText>{visibleFolderName(effectiveFolder)}</OverflowFadeText>
          ) : undefined
        }
        onOpen={() => showChatFolder(conversationId)}
      />
      {extraFolders.map((extra) => (
        <ActivityRow
          key={extra.id}
          leading={<FileNameIcon name={nameOf(extra.folderPath)} kind="folder" />}
          label={nameOf(extra.folderPath)}
          value={extra.worktreeBranch || extra.worktreeMode}
          onOpen={() => threadFoldersPort.maybe()?.openManageFolders(conversationId)}
        />
      ))}
      {(grants.data ?? [])
        .filter((grant) => !extraPaths.has(grant.root))
        .map((grant) => (
          <ActivityRow
            key={grant.id}
            leading={<FileNameIcon name={nameOf(grant.root)} kind="folder" />}
            label={nameOf(grant.root)}
            value={grant.caps === "read" ? "Read only" : undefined}
            onOpen={() => openTool("files")}
            menuLabel={`${nameOf(grant.root)} actions`}
            menu={<GrantMenu grant={grant} />}
          />
        ))}
      <ActivityRow
        icon={FolderPlus}
        label={threadFoldersPort.maybe() ? "Manage folders…" : "Add"}
        onOpen={() => {
          const port = threadFoldersPort.maybe();
          if (port) port.openManageFolders(conversationId);
          else void addFolder(agent.id);
        }}
      />
      <ChatGitRows conversationId={conversationId} workingFolder={effectiveFolder} />
    </ActivitySection>
  );
}

const turnIcons: Record<string, LucideIcon> = {
  replies: MessagesSquare,
  last: Clock,
  average: Hourglass,
  longest: TimerReset,
  "last-tokens": Coins,
  reasoning: Brain,
  "turn-cost": Receipt,
};

function TurnStatsSection() {
  const [open, setOpen] = useState(false);
  const messages = useChatMessages();
  const stats = useMemo(() => turnStats(messages), [messages]);
  if (!stats.finished && !stats.stopped) return null;
  const turns = stats.finished + stats.stopped;
  return (
    <ActivitySection
      title="Turns"
      subject={turns === 1 ? "1 turn" : `${turns} turns`}
      open={open}
      onToggle={() => setOpen((value) => !value)}
    >
      {turnFacts(stats, tookText).map((fact) => (
        <ActivityRow
          key={fact.id}
          icon={turnIcons[fact.id]}
          label={fact.label}
          value={<OverflowFadeText>{fact.value}</OverflowFadeText>}
        />
      ))}
    </ActivitySection>
  );
}

export function openInFilesPane(path: string) {
  openFileTool(path);
}

export function useOutputActions(conversationId: string, agent: AgentProfile) {
  const outputs = useChatOutputs(conversationId);
  const [busy, setBusy] = useState("");
  const add = async (output: ChatOutput) => {
    if (!agent.space_id) return failed(null, "This agent's chat belongs to no Space.");
    setBusy(output.path);
    try {
      await chatActivityAPI.addToArtifacts(agent.space_id, conversationId, output.path);
      notify({
        message: output.artifact
          ? `Uploaded a new version of ${output.name}.`
          : `Added ${output.name} to the Project's artifacts.`,
      });
      await outputs.reload();
    } catch (cause) {
      failed(cause, `${output.name} couldn't be added to artifacts.`);
    } finally {
      setBusy("");
    }
  };
  const reveal = (output: ChatOutput) =>
    void filesAPI
      .reveal(output.absolute)
      .catch((cause: unknown) => failed(cause, "Couldn't show that file."));
  return { outputs, busy, add, reveal };
}

export function OutputMenu(props: {
  output: ChatOutput;
  busy: boolean;
  onOpen(): void;
  onAdd(): void;
  onReveal(): void;
  onSaved?(): void;
}) {
  return (
    <>
      <MenuItem icon={SquareArrowOutUpRight} label="Open" onSelect={props.onOpen} />
      {props.onSaved ? (
        <MenuItem
          icon={spaceIcons.artifacts}
          label={`View version ${props.output.version} in Library`}
          disabled={props.busy}
          onSelect={props.onSaved}
        />
      ) : null}
      <MenuItem
        icon={Upload}
        label={props.output.artifact ? "Upload a new version" : "Add to artifacts"}
        disabled={props.busy}
        onSelect={props.onAdd}
      />
      <MenuItem icon={FolderOpen} label="Show in folder" onSelect={props.onReveal} />
    </>
  );
}

function OutputSection({ conversationId, agent }: { conversationId: string; agent: AgentProfile }) {
  const { outputs, busy, add, reveal } = useOutputActions(conversationId, agent);
  const saved = useSavedOutput(conversationId, agent.space_id);
  const list = outputs.data ?? [];
  if (!list.length) return null;
  const open = (output: ChatOutput) => openInFilesPane(output.absolute);
  return (
    <ActivitySection title="Outputs" subject={String(list.length)}>
      {list.map((output) => (
        <ActivityRow
          key={output.path}
          leading={<FileNameIcon name={output.name} />}
          label={output.path}
          value={output.artifact ? "In artifacts" : undefined}
          onOpen={() => open(output)}
          menuLabel={`${output.name} actions`}
          menu={
            <OutputMenu
              output={output}
              busy={busy === output.path}
              onOpen={() => open(output)}
              onSaved={saved(output)}
              onAdd={() => void add(output)}
              onReveal={() => reveal(output)}
            />
          }
        />
      ))}
    </ActivitySection>
  );
}

export function placeName(place: ChatPlaceChanges) {
  return place.kind === "chat" ? "Working folder" : nameOf(place.root);
}

function ChangeSection({ conversationId }: { conversationId: string }) {
  const changes = useChatChanges(conversationId);
  const places = changes.data?.places ?? [];
  if (!places.length) return null;
  return (
    <ActivitySection title="Changes">
      {places.map((place) => (
        <ActivityRow
          key={place.root}
          icon={FileDiff}
          label={placeName(place)}
          value={
            <ToolLines
              added={place.files.reduce((sum, file) => sum + file.added, 0)}
              removed={place.files.reduce((sum, file) => sum + file.removed, 0)}
            />
          }
          onOpen={() => openTool("changes")}
        />
      ))}
    </ActivitySection>
  );
}

/** The Overview's own bar. The button that opens it stays in the chat's. */
export function ChatActivityHeader(props: {
  conversationId: string;
  /** What it shows is kept up to date for it, so there is nothing to refresh. */
  live?: boolean;
}) {
  const { busy, refresh } = useRefreshOverview(props.conversationId);
  const { name, command } = chatToolInfo.activity;
  const shortcut = useShortcutLabel(command);
  return (
    <FramedBar
      start={
        <Text size="control" weight="semibold" tone="bright">
          {name}
        </Text>
      }
    >
      {props.live ? null : (
        <IconButton label="Refresh" disabled={busy} onClick={() => void refresh()}>
          <RefreshCw className={busy ? "animate-spin" : undefined} />
        </IconButton>
      )}
      <CoveringPanelClose
        name={name}
        shortcut={shortcut || undefined}
        onClose={() => useSidePanel.getState().closeActivity()}
      />
    </FramedBar>
  );
}

export function ChatActivity(props: {
  conversationId: string;
  agent: AgentProfile;
  channelName?: string;
  channelId?: string;
  workingFolder?: string;
}) {
  const { value, set } = useActivityLayout();
  const items = activityItems(value);
  const sections: Record<ActivityId, ReactNode> = {
    environment: <EnvironmentSection {...props} />,
    session: <SessionSection {...props} />,
    context: <ContextSection {...props} />,
    tasks: <PlanSections />,
    outputs: <OutputSection {...props} />,
    changes: <ChangeSection conversationId={props.conversationId} />,
    turns: <TurnStatsSection />,
    machineLoad: <ActivityLoad />,
  };
  return (
    <ActivityPanel>
      {items.map(({ id, visible }) =>
        visible ? <Fragment key={id}>{sections[id]}</Fragment> : null,
      )}
      <ActivityDetailsMenu
        items={items}
        onVisibility={(id, visible) => set((layout) => showActivitySection(layout, id, visible))}
        onMove={(id, target) => set((layout) => moveActivitySection(layout, id, target))}
        onReset={() => set(defaultActivity)}
      />
    </ActivityPanel>
  );
}
