import {
  chatUsage,
  formatTokens,
  turnFacts,
  turnStats,
  usageFacts,
  type UsageFact,
} from "@misty/agent-kit/conversation/chatUsage";
import { engineName } from "@misty/agent-kit/engines/engineNames";
import { effortLabel } from "@misty/agent-kit/engines/engineModels";
import { tookText } from "@misty/agent-kit/progress/stepView";
import { showsTodos, todoTasks } from "@misty/agent-kit/turns/todoTasks";
import {
  AgentLogo,
  ChangedFileRow,
  EmptyState,
  GroupRow,
  Meter,
  PageHeader,
  RowGroup,
  SectionHeading,
  Text,
  TurnTasks,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import {
  ArrowDownUp,
  Box,
  Brain,
  Clock,
  Coins,
  DatabaseZap,
  FileDiff,
  Folder,
  Gauge,
  GitCommitHorizontal,
  GitPullRequest,
  Hourglass,
  MessagesSquare,
  Monitor,
  Receipt,
  SquareTerminal,
  TimerReset,
  type LucideIcon,
  CircleDot,
  Waypoints,
} from "lucide-react-native";
import { useEffect, useMemo, type ReactNode } from "react";
import { ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { usePlace, useStore } from "@/state/store";
import { readTurn } from "@/state/turnReading";
import type { Conversation } from "@/state/types";
import type { Pages, PagesNavigation } from "@/app/shell/pages";
import { BuildRows } from "./chat_work/BuildRows";
import { backgroundWork } from "./TasksScreen";
import { ThreadMediaPanel } from "./ThreadMediaPanel";

const icons: Record<string, LucideIcon> = {
  tokens: ArrowDownUp,
  cost: Coins,
  cache: DatabaseZap,
  replies: MessagesSquare,
  last: Clock,
  average: Hourglass,
  longest: TimerReset,
  "last-tokens": Coins,
  reasoning: Brain,
  "turn-cost": Receipt,
};

/** What a conversation works on, what it changed and what it used. All but the repository is readable while its computer sleeps. */
export function OverviewScreen({ route, navigation }: NativeStackScreenProps<Pages, "Overview">) {
  const conversation = useStore((state) =>
    state.conversations.find((item) => item.id === route.params.id),
  );
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader title="Overview" line={conversation?.title} onBack={navigation.goBack} />
      {conversation ? (
        <Overview conversation={conversation} navigation={navigation} />
      ) : (
        <EmptyState title="This conversation was archived" />
      )}
    </View>
  );
}

/** The files the shown turns changed, each with the last turn that did. */
function changedFiles({ turns }: Conversation) {
  const seen = new Map<string, { path: string; added?: number; removed?: number; runId: string }>();
  for (const turn of turns.toReversed())
    for (const file of readTurn(turn).body.changes)
      if (!seen.has(file.path)) seen.set(file.path, { ...file, runId: turn.run.id });
  return [...seen.values()];
}

function Overview({
  conversation,
  navigation,
}: {
  conversation: Conversation;
  navigation: PagesNavigation;
}) {
  const { id, turns, workspace_id: workspaceId } = conversation;
  const { bottom } = useSafeAreaInsets();
  const { workspace, computer } = usePlace(conversation);
  useEffect(() => void useStore.getState().load(id), [id]);
  const { files, usage, facts, model, effort } = useMemo(() => {
    const readings = turns.map(readTurn);
    const replies = readings.flatMap(({ reply }) => reply ?? []);
    return {
      files: changedFiles(conversation),
      usage: chatUsage(replies.map((reply) => reply.usage)),
      facts: turnFacts(turnStats(replies), tookText),
      model: replies.findLast((reply) => reply.model)?.model,
      effort: readings.findLast(({ view }) => view?.effort)?.view?.effort,
    };
  }, [conversation, turns]);
  const { running, ended, commands } = useMemo(() => backgroundWork({ turns }), [turns]);
  const busy = running.length + commands;
  const last = turns.at(-1);
  const reading = last && readTurn(last);
  const todos =
    reading && showsTodos(reading.body.todos.todos, reading.live) ? reading.body.todos : undefined;
  return (
    <ScrollView
      className="flex-1"
      contentContainerClassName="w-full max-w-3xl self-center gap-4 pt-2"
      contentContainerStyle={{ paddingBottom: bottom + 18 }}
    >
      <Group title="Environment">
        <GroupRow
          icon={Box}
          label="Workspace"
          value={workspace?.name ?? "Removed"}
          onPress={
            workspace ? () => navigation.navigate("Workspace", { id: workspace.id }) : undefined
          }
        />
        <GroupRow
          icon={Monitor}
          label="Computer"
          value={
            computer ? `${computer.name}${computer.online ? "" : ", asleep or offline"}` : "Removed"
          }
        />
        <GroupRow
          icon={Folder}
          label="Files"
          onPress={() => navigation.navigate("Folder", { workspaceId, path: "" })}
        />
        <GroupRow
          icon={SquareTerminal}
          label="Terminal"
          onPress={() => navigation.navigate("Terminal", { workspaceId })}
        />
        <GroupRow
          icon={FileDiff}
          label="Changes"
          value={conversation.branch}
          onPress={() => navigation.navigate("Changes", { workspaceId })}
        />
        <GroupRow
          icon={GitCommitHorizontal}
          label="Commits"
          onPress={() => navigation.navigate("Commits", { workspaceId })}
        />
        <GroupRow
          icon={GitPullRequest}
          label="Pull requests"
          onPress={() => navigation.navigate("PullRequests", { workspaceId })}
        />
        <GroupRow
          icon={CircleDot}
          label="Issues"
          onPress={() => navigation.navigate("Issues", { workspaceId })}
        />
      </Group>
      <BuildRows conversation={conversation} navigation={navigation} />
      <Group title="Session">
        <GroupRow
          face={<AgentLogo agent={conversation.engine_id} />}
          label="Agent"
          value={[engineName(conversation.engine_id), model].filter(Boolean).join(" · ")}
        />
        {effort ? <GroupRow icon={Gauge} label="Effort" value={effortLabel(effort)} /> : null}
        <GroupRow
          icon={Waypoints}
          label="Background tasks"
          value={busy ? `${busy} running` : ended.length ? `${ended.length} finished` : "None"}
          onPress={() => navigation.navigate("BackgroundTasks", { id })}
        />
        <Facts facts={usageFacts(usage)} />
      </Group>
      <View className="gap-1">
        <SectionHeading title="Context" />
        {usage.used && usage.window ? (
          <Meter
            label="Used"
            value={`${formatTokens(usage.used)} of ${formatTokens(usage.window)}`}
            share={usage.used / usage.window}
            className="mx-3 rounded-xl bg-row-hover px-3.5 py-3"
          />
        ) : (
          <Text tone="muted" className="px-4">
            {usage.used
              ? `${formatTokens(usage.used)} used`
              : turns.length
                ? "Not reported"
                : "Nothing sent yet"}
          </Text>
        )}
      </View>
      {todos ? (
        <View className="px-4 pt-2">
          <TurnTasks head={todos.note} tasks={todoTasks(todos.todos, Boolean(reading?.live))} />
        </View>
      ) : null}
      {files.length ? (
        <View className="gap-1">
          <SectionHeading title="Changed here" count={files.length} />
          {files.map(({ runId, ...file }) => (
            <ChangedFileRow
              key={file.path}
              {...file}
              onPress={() =>
                navigation.navigate("Diff", { conversationId: id, runId, path: file.path })
              }
            />
          ))}
        </View>
      ) : null}
      <ThreadMediaPanel
        computerId={computer?.id}
        computerName={computer?.name}
        online={Boolean(computer?.online)}
      />
      {facts.length ? (
        <Group title="Turns">
          <Facts facts={facts} />
        </Group>
      ) : null}
    </ScrollView>
  );
}

const Group = ({ title, children }: { title: string; children: ReactNode }) => (
  <View className="gap-1">
    <SectionHeading title={title} />
    <RowGroup>{children}</RowGroup>
  </View>
);

const Facts = ({ facts }: { facts: UsageFact[] }) =>
  facts.map((fact) => (
    <GroupRow key={fact.id} icon={icons[fact.id]} label={fact.label} value={fact.value} />
  ));
