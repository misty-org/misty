import {
  ArrowDownUp,
  Bot,
  Brain,
  Check,
  Circle,
  CircleDot,
  CircleSlash,
  Clock,
  Coins,
  DatabaseZap,
  FileDiff,
  FolderOpen,
  FolderPlus,
  FoldVertical,
  Gauge,
  Hourglass,
  Layers,
  MessagesSquare,
  Plug,
  Receipt,
  RefreshCw,
  ScrollText,
  Settings,
  SquareArrowOutUpRight,
  Timer,
  TimerReset,
  Upload,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import {
  ActionBar,
  ActivityPanel,
  ActivityRow,
  ActivityMore,
  ActivitySection,
  ContextUsage,
  type ContextUsageTone,
  IconButton,
  LetterTile,
  iconBarItem,
  Mark,
  MenuCheckItem,
  MenuItem,
  notify,
  OverflowFadeText,
  spaceIcons,
  ToolLines,
} from "@misty/ui";
import type { AgentProfile } from "@/shared/schemas";
import { useCachedResource, refreshWatchedCachedResources } from "@/api/cache/cached_resource";
import { requestAgentSettings } from "@/shared/lib/open_agent_settings";
import { pickPaths } from "@/shared/lib/file_pick";
import { disk, FileNameIcon, type FolderGrant } from "@/features/files";
import { giveFolderTo } from "@/features/agents/grants/GiveFolderDialog";
import { projectNames } from "@/features/agents/personal/project_names";
import { mistyEngine, useEnginesList } from "@/features/agents/engines/engines_api";
import { useChatChoices } from "@/features/agents/conversations/composer/controls/composer_choices";
import { effortLabel } from "@/features/agents/conversations/composer/controls/engine_options";
import { kitItemName, useComputerKit } from "@/features/agents/kit/agent_kit";
import { MOST_TURNS, useSessionGoals } from "@/features/agents/goals/session_goals";
import { chatKey } from "@/features/agents/conversations/state/draft_chat";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";
import { endedState } from "@/features/agents/conversations/view/engine/engine_turn_store";
import type { EngineTodo } from "@/features/agents/runs/invocations/invocation_event_types";
import { usageLimits, windowLength, type LimitWindow } from "@/features/engine-config/usage";
import { filesAPI } from "./files/files_api";
import { useFilesStore } from "./files/files_store";
import {
  chatActivityAPI,
  useChatChanges,
  useChatOutputs,
  type ChatOutput,
  type ChatPlaceChanges,
} from "./chat_activity_api";
import { useChatUsage, useContextBreakdown, useLatestTurn } from "./chat_session";
import { formatCost, turnStats } from "./chat_usage";
import { formatTokens, tookText } from "@/features/agents/conversations/view/meta/format";
import { useChatDialog, useSidePanel } from "./side_panel_store";


export const nameOf = (path: string) => path.split(/[\\/]/).filter(Boolean).pop() ?? path;

const failed = (cause: unknown, fallback: string) =>
  notify({ message: cause instanceof Error ? cause.message : fallback, tone: "error" });

export const folderGrantsKey = (agentId: string) => `agents/folder-grants:${agentId}`;

export function useFolderGrants(agentId: string) {
  return useCachedResource(agentId ? folderGrantsKey(agentId) : null, () =>
    disk.folderGrants(agentId),
  );
}

export const reloadFolderGrants = () => refreshWatchedCachedResources("agents/folder-grants:");

export function useProjectName(agent: AgentProfile) {
  const [name, setName] = useState("");
  useEffect(() => {
    const lookup = projectNames.maybe();
    if (!agent.project_id || !agent.space_id || !lookup) return;
    let live = true;
    void lookup(agent.space_id, agent.project_id).then(
      (found) => live && setName(found),
      () => undefined,
    );
    return () => {
      live = false;
    };
  }, [agent.space_id, agent.project_id]);
  return name;
}

const todoIcons = {
  complete: Check,
  active: CircleDot,
  blocked: CircleSlash,
  dropped: CircleSlash,
  pending: Circle,
} as const;

const MOST_TASKS = 6;

const MIN_SPIN_MS = 600;

function useEngineLimits(engine: string) {
  const supported = engine === "claude" || engine === "codex";
  const [windows, setWindows] = useState<LimitWindow[]>([]);
  const [busy, setBusy] = useState(false);
  const load = useCallback(
    async (refresh: boolean) => {
      if (!supported) return;
      setBusy(true);
      try {
        const [result] = await Promise.all([
          usageLimits({ providers: [engine as "claude" | "codex"], refresh }),
          refresh ? new Promise((done) => setTimeout(done, MIN_SPIN_MS)) : null,
        ]);
        const provider = result.providers.find((item) => item.id === engine);
        setWindows(provider?.status === "ok" ? provider.windows : []);
      } catch {
        setWindows([]);
      } finally {
        setBusy(false);
      }
    },
    [engine, supported],
  );
  useEffect(() => {
    setWindows([]);
    void load(false);
  }, [load]);
  return { windows, busy, refresh: () => void load(true) };
}

function windowName(window: LimitWindow): string {
  if (window.label) return window.label;
  if (window.kind === "weekly") return "Weekly";
  if (window.windowSeconds) return windowLength(window.windowSeconds);
  return "Plan";
}

function SessionSection({ conversationId, agent }: { conversationId: string; agent: AgentProfile }) {
  const engines = useEnginesList().data;
  const engineId = agent.engine || mistyEngine;
  const outside = engineId !== mistyEngine;
  const engineName = outside
    ? (engines?.find((item) => item.id === engineId)?.name ?? engineId)
    : "Misty";
  const turn = useLatestTurn(conversationId);
  const choices = useChatChoices(conversationId);
  const usage = useChatUsage(conversationId);
  const limits = useEngineLimits(outside ? engineId : "");
  const model = turn?.model || choices.model;
  const helpers = turn?.helpers.filter((helper) => !endedState(helper.state)).length ?? 0;
  const plans = [...limits.windows].sort(
    (a, b) => Number(b.kind === "session") - Number(a.kind === "session"),
  );
  const memory = Boolean(agent.project_id) && !agent.system_managed;
  const settings = () => requestAgentSettings(agent.id);
  return (
    <ActivitySection
      title="Session"
      subject={
        <span className="flex min-w-0 items-center gap-1.5">
          {agent.engine ? <Mark of={`engine:${agent.engine}`} size="1em" /> : null}
          <OverflowFadeText>{model || engineName}</OverflowFadeText>
        </span>
      }
    >
      <ActivityRow
        icon={Bot}
        label={agent.name}
        onOpen={settings}
      />
      <ActivityRow icon={ScrollText} label="Instructions" onOpen={settings} />
      {memory ? (
        <ActivityRow
          icon={Brain}
          label="Memory"
          onOpen={() => useChatDialog.getState().show({ kind: "memory" })}
        />
      ) : null}
      {usage.replies ? (
        <ActivityRow
          icon={ArrowDownUp}
          label="Tokens"
          value={`${formatTokens(usage.totalIn)} in, ${formatTokens(usage.totalOut)} out`}
        />
      ) : null}
      {usage.costUsd === undefined ? null : (
        <ActivityRow icon={Coins} label="Cost" value={formatCost(usage.costUsd)} />
      )}
      {usage.cacheHit === undefined ? null : (
        <ActivityRow
          icon={DatabaseZap}
          label="Cache hit"
          value={`${Math.round(usage.cacheHit * 100)}%`}
        />
      )}
      {turn?.effort ? (
        <ActivityRow icon={Gauge} label="Effort" value={effortLabel(turn.effort)} />
      ) : null}
      {helpers ? (
        <ActivityRow
          icon={Layers}
          label="Sub-agents"
          value={helpers === 1 ? "1 working" : `${helpers} working`}
        />
      ) : null}
      {plans.map((plan, index) => (
        <ActivityRow
          key={`${plan.kind}:${plan.label ?? index}`}
          icon={Timer}
          label={`${windowName(plan)} usage`}
          value={
            <span className="flex items-center gap-1">
              {Math.round(plan.usedPercent)}%
              {index ? null : (
                <ActionBar
                  label="Usage actions"
                  size="sm"
                  width="content"
                  items={[
                    iconBarItem({
                      id: "refresh",
                      icon: RefreshCw,
                      label: "Refresh usage",
                      size: "sm",
                      priority: 1,
                      loading: limits.busy,
                      onSelect: limits.refresh,
                    }),
                  ]}
                />
              )}
            </span>
          }
        />
      ))}
    </ActivitySection>
  );
}

const MOST_CONNECTORS = 3;

function ConnectorsSection({ agent }: { agent: AgentProfile }) {
  const here = useComputerKit();
  const [all, setAll] = useState(false);
  const chosen = agent.connectors ?? [];
  const choose = () => useChatDialog.getState().show({ kind: "connectors" });
  const shown = all ? chosen : chosen.slice(0, MOST_CONNECTORS);
  return (
    <ActivitySection
      title="Connectors"
      end={
        <IconButton label="Choose connectors" onClick={choose}>
          <Settings />
        </IconButton>
      }
    >
      {chosen.length ? null : <ActivityRow icon={Plug} label="Add connectors" onOpen={choose} />}
      {shown.map((id) => {
        const name = kitItemName("connectors", id, here);
        const present = Boolean(here?.connectors.some((item) => item.id === id));
        return (
          <ActivityRow
            key={id}
            leading={<LetterTile name={name} size="glyph" />}
            label={name}
            action={here && !present ? { label: "Sign in", onSelect: choose } : undefined}
          />
        );
      })}
      {chosen.length > MOST_CONNECTORS ? (
        <ActivityMore
          label={all ? "Show less" : "Show more"}
          expanded={all}
          onSelect={() => setAll((value) => !value)}
        />
      ) : null}
    </ActivitySection>
  );
}

const partTones: ContextUsageTone[] = ["blue", "orange", "cyan", "purple", "pink"];

function ContextSection({ conversationId, agent }: { conversationId: string; agent: AgentProfile }) {
  const usage = useChatUsage(conversationId);
  const breakdown = useContextBreakdown(conversationId, agent.engine || "", usage.replies);
  const used = breakdown?.used || usage.used;
  const window = breakdown?.window || usage.window;
  if (!used) return <ActivitySection title="Context" subject="Nothing sent yet" />;
  if (!window)
    return <ActivitySection title="Context" subject={`${formatTokens(used)} used`} />;
  const parts = (breakdown?.categories ?? [])
    .filter((category) => category.kind === "used" && category.tokens > 0)
    .map((category, index) => ({
      id: category.name,
      label: category.name,
      tokens: category.tokens,
      tone: partTones[index] ?? ("grey" as const),
    }));
  return (
    <ActivitySection title="Context">
      <ContextUsage used={used} window={window} parts={parts} format={formatTokens} />
      {breakdown?.autoCompactAt ? (
        <ActivityRow
          icon={FoldVertical}
          label="Auto-compact at"
          value={formatTokens(breakdown.autoCompactAt)}
        />
      ) : null}
    </ActivitySection>
  );
}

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

function PlanSections({ conversationId }: { conversationId: string }) {
  const turn = useLatestTurn(conversationId);
  const goal = useSessionGoals((state) => state.goals[chatKey(conversationId)]);
  return (
    <>
      {turn?.todos.length ? <TasksSection todos={turn.todos} /> : null}
      {goal ? (
        <ActivitySection title="Goal" subject={`${goal.turns}/${MOST_TURNS}`}>
          <ActivityRow label={goal.text} />
        </ActivitySection>
      ) : null}
    </>
  );
}

export const accessName = (grant: FolderGrant) =>
  grant.caps === "read_write" ? "Read and change" : "Read only";

export async function addFolder(agentId: string) {
  const [path] = await pickPaths({ folders: true, title: "Add a folder" });
  if (path && (await giveFolderTo(agentId, path))) await reloadFolderGrants();
}

export const showChatFolder = (conversationId: string) =>
  void chatActivityAPI
    .showFolder(conversationId)
    .catch((cause: unknown) => failed(cause, "Couldn't show the folder."));

export function GrantMenu({ grant }: { grant: FolderGrant }) {
  const act = (work: Promise<unknown>, fallback: string) =>
    void work.then(reloadFolderGrants, (cause: unknown) => failed(cause, fallback));
  return (
    <>
      <MenuCheckItem
        label="Read only"
        checked={grant.caps === "read"}
        onCheckedChange={(readOnly) =>
          act(
            disk.giveFolder({ agentId: grant.agentId, path: grant.root, writes: !readOnly }),
            "The folder's access couldn't be changed.",
          )
        }
      />
      <MenuItem
        icon={CircleSlash}
        label="Remove access"
        onSelect={() => act(disk.removeFolderGrant(grant.id), "The folder couldn't be removed.")}
      />
    </>
  );
}

function EnvironmentSection({
  conversationId,
  agent,
}: {
  conversationId: string;
  agent: AgentProfile;
}) {
  const grants = useFolderGrants(agent.id);
  const project = useProjectName(agent);
  return (
    <ActivitySection
      title="Environment"
      end={
        <IconButton
          label="Environment details"
          onClick={() => useChatDialog.getState().show({ kind: "environment", conversationId })}
        >
          <Settings />
        </IconButton>
      }
    >
      {agent.project_id ? (
        <ActivityRow
          icon={spaceIcons.projects}
          label={project || "Project"}
          onOpen={() => useChatDialog.getState().show({ kind: "environment", conversationId })}
        />
      ) : null}
      <ActivityRow
        icon={FolderOpen}
        label="Working folder"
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
      <ActivityRow icon={FolderPlus} label="Add folder" onOpen={() => void addFolder(agent.id)} />
    </ActivitySection>
  );
}

function TurnStatsSection({ conversationId }: { conversationId: string }) {
  const [open, setOpen] = useState(false);
  const messages = useMistyStore(
    (state) => state.conversations.find((chat) => chat.id === conversationId)?.messages,
  );
  const stats = useMemo(() => turnStats(messages ?? []), [messages]);
  if (!stats.finished && !stats.stopped) return null;
  const turns = stats.finished + stats.stopped;
  return (
    <ActivitySection
      title="Turn stats"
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
        <ActivityRow icon={Clock} label="Last turn" value={tookText(stats.lastMs)} />
      ) : null}
      {stats.averageMs ? (
        <ActivityRow icon={Hourglass} label="Average turn" value={tookText(stats.averageMs)} />
      ) : null}
      {stats.longestMs && turns > 1 ? (
        <ActivityRow icon={TimerReset} label="Longest turn" value={tookText(stats.longestMs)} />
      ) : null}
      {stats.lastIn !== undefined ? (
        <ActivityRow
          icon={Coins}
          label="Last turn tokens"
          value={`${formatTokens(stats.lastIn)} in, ${formatTokens(stats.lastOut ?? 0)} out`}
        />
      ) : null}
      {stats.lastReasoning ? (
        <ActivityRow icon={Brain} label="Reasoning" value={formatTokens(stats.lastReasoning)} />
      ) : null}
      {stats.averageCostUsd !== undefined ? (
        <ActivityRow icon={Receipt} label="Cost per turn" value={formatCost(stats.averageCostUsd)} />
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
}) {
  return (
    <>
      <MenuItem icon={SquareArrowOutUpRight} label="Open" onSelect={props.onOpen} />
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

export function ChatActivity(props: { conversationId: string; agent: AgentProfile }) {
  return (
    <ActivityPanel>
      <EnvironmentSection {...props} />
      <SessionSection {...props} />
      <ConnectorsSection agent={props.agent} />
      <ContextSection {...props} />
      <PlanSections conversationId={props.conversationId} />
      <OutputSection {...props} />
      <ChangeSection conversationId={props.conversationId} />
      <TurnStatsSection conversationId={props.conversationId} />
    </ActivityPanel>
  );
}
