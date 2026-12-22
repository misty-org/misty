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
  SquareArrowOutUpRight,
  TimerReset,
  Upload,
} from "lucide-react";
import { Fragment, useMemo, useState, type ReactNode } from "react";
import {
  ActivityDetailsMenu,
  ActivityPanel,
  ActivityRow,
  ActivitySection,
  MenuItem,
  notify,
  OverflowFadeText,
  spaceIcons,
  ToolLines,
} from "@misty/ui";
import type { AgentProfile } from "@/shared/schemas";
import { FileNameIcon } from "@/features/files";
import { useChatMessages } from "@/features/agents/conversations/state/chat_messages";
import type { EngineTodo } from "@/features/agents/runs/invocations/invocation_event_types";
import { filesAPI } from "./files/files_api";
import { useFilesStore } from "./files/files_store";
import {
  chatActivityAPI,
  useChatChanges,
  useChatOutputs,
  type ChatOutput,
  type ChatPlaceChanges,
} from "./chat_activity_api";
import { useSavedOutput } from "./use_saved_output";
import { useLatestTurn } from "./chat_session";
import { formatCost, turnStats } from "./chat_usage";
import { formatTokens, tookText } from "@/features/agents/conversations/view/meta/format";
import { useSidePanel } from "./side_panel_store";
import { ContextSection, SessionSection } from "./ActivitySessionSections";
import { useChatFolder } from "@/features/agents/shared-folders/chat_folder";

import { ActivityLoad } from "./ActivityLoad";
import {
  activityItems,
  defaultActivity,
  moveActivitySection,
  showActivitySection,
  useActivityLayout,
  type ActivityId,
} from "./activity_details";
import { ResolvedEnvironmentRows } from "./ResolvedEnvironmentOverview";
import { GrantMenu, addFolder, useFolderGrants } from "./AgentFolders";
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
      {(grants.data ?? []).map((grant) => (
        <ActivityRow
          key={grant.id}
          leading={<FileNameIcon name={nameOf(grant.root)} kind="folder" />}
          label={nameOf(grant.root)}
          value={grant.caps === "read" ? "Read only" : undefined}
          onOpen={() => useSidePanel.getState().open("files")}
          menuLabel={`${nameOf(grant.root)} actions`}
          menu={<GrantMenu grant={grant} />}
        />
      ))}
      <ActivityRow icon={FolderPlus} label="Add" onOpen={() => void addFolder(agent.id)} />
      <ResolvedEnvironmentRows
        conversationId={conversationId}
        agent={agent}
        workingFolder={effectiveFolder}
      />
    </ActivitySection>
  );
}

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
      <ActivityRow
        icon={MessagesSquare}
        label="Replies"
        value={
          stats.stopped
            ? `${stats.finished} finished, ${stats.stopped} stopped`
            : String(stats.finished)
        }
      />
      {stats.lastMs ? (
        <ActivityRow icon={Clock} label="Last" value={tookText(stats.lastMs)} />
      ) : null}
      {stats.averageMs ? (
        <ActivityRow icon={Hourglass} label="Average" value={tookText(stats.averageMs)} />
      ) : null}
      {stats.longestMs && turns > 1 ? (
        <ActivityRow icon={TimerReset} label="Longest" value={tookText(stats.longestMs)} />
      ) : null}
      {stats.lastIn !== undefined ? (
        <ActivityRow
          icon={Coins}
          label="Tokens"
          value={
            <OverflowFadeText>{`Last turn: ${formatTokens(stats.lastIn)} in, ${formatTokens(stats.lastOut ?? 0)} out`}</OverflowFadeText>
          }
        />
      ) : null}
      {stats.lastReasoning ? (
        <ActivityRow icon={Brain} label="Reasoning" value={formatTokens(stats.lastReasoning)} />
      ) : null}
      {stats.averageCostUsd !== undefined ? (
        <ActivityRow
          icon={Receipt}
          label="Cost"
          value={`${formatCost(stats.averageCostUsd)} per turn`}
        />
      ) : null}
    </ActivitySection>
  );
}

export function openInFilesPane(path: string) {
  void useFilesStore.getState().openFile(path);
  useSidePanel.getState().open("files");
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
          onOpen={() => useSidePanel.getState().open("changes")}
        />
      ))}
    </ActivitySection>
  );
}

export function ChatActivity(props: {
  overview?: ReactNode;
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
      {props.overview}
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
