import {
  cancelWait,
  chatWork,
  clearGoal,
  pauseGoal,
  resumeGoal,
  setChatLimit,
  stopLoop,
  type ChatGoal,
  type ChatGoalState,
  type ChatLoop,
  type ChatWait,
  type ChatWork,
} from "@misty/agent-kit/build/chats";
import { loopPace } from "@misty/agent-kit/composer/chatCommands";
import { formatCost, formatTokens } from "@misty/agent-kit/conversation/chatUsage";
import { tookText } from "@misty/agent-kit/progress/stepView";
import {
  Badge,
  Button,
  ButtonPair,
  GroupRow,
  IconButton,
  Notice,
  RowGroup,
  Text,
  type ItemTone,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Clock, MessagesSquare, SquareTerminal, X } from "lucide-react-native";
import { View } from "react-native";
import { SavingField } from "@/features/bots/SavingField";
import { useDoing } from "@/state/asked";
import { millis } from "@/state/buildFollow";
import { useStore } from "@/state/store";
import type { Conversation } from "@/state/types";
import type { Pages, PagesNavigation } from "@/app/shell/pages";
import { BuildList, BuildPage, Part, useChatBuild } from "./BuildPage";

const when = (at: number) => {
  const date = new Date(millis(at));
  return date.toDateString() === new Date().toDateString()
    ? date.toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" })
    : date.toLocaleString(undefined, {
        month: "short",
        day: "numeric",
        hour: "numeric",
        minute: "2-digit",
      });
};

/** What a chat does without being asked again: what it waits for, what it repeats, its goal, and where it stops. */
export function ByItselfScreen({ route, navigation }: NativeStackScreenProps<Pages, "ByItself">) {
  return (
    <BuildPage id={route.params.conversationId} title="By itself" onBack={navigation.goBack}>
      {(conversation) => <Work conversation={conversation} navigation={navigation} />}
    </BuildPage>
  );
}

function Work({
  conversation,
  navigation,
}: {
  conversation: Conversation;
  navigation: PagesNavigation;
}) {
  const { id } = conversation;
  const { computer, asked } = useChatBuild(conversation, "chats", "work", (host) =>
    chatWork(id, host),
  );
  const { doing, problem, run } = useDoing();
  const host = computer?.id;
  const change = (name: string, work: () => Promise<ChatWork>) =>
    void run(name, async () => asked.take(await work()));
  return (
    <BuildList
      conversation={conversation}
      title="By itself"
      label="Reading what it does by itself"
      computer={computer}
      asked={asked}
      problem={problem}
      onBack={navigation.goBack}
    >
      {({ waits, loop, goal, limit, spent, tells_cost: tellsCost, paused }) => (
        <>
          {paused ? <Notice tone="error" message={paused} className="mx-3" /> : null}
          <Part title="Waits for" count={waits.length || undefined}>
            {waits.length ? (
              <RowGroup>
                {waits.map((wait) => (
                  <Waiting
                    key={wait.id}
                    wait={wait}
                    held={Boolean(doing)}
                    onCancel={() => change(wait.id, () => cancelWait(id, wait.id, host))}
                  />
                ))}
              </RowGroup>
            ) : (
              <Text tone="muted" className="px-4">
                Nothing
              </Text>
            )}
          </Part>
          {loop ? (
            <Loop
              loop={loop}
              doing={doing}
              onStop={() => change("loop", () => stopLoop(id, host))}
            />
          ) : null}
          {goal ? (
            <Goal
              goal={goal}
              doing={doing}
              onPause={() => change("pause", () => pauseGoal(id, host))}
              onResume={() => change("resume", () => resumeGoal(id, host))}
              onClear={() => change("clear", () => clearGoal(id, host))}
            />
          ) : null}
          <Part title="Limit">
            <View className="gap-3 px-3">
              <SavingField
                optional
                number
                label="Tokens"
                hint={`${formatTokens(spent.tokens)} used so far. Leave it empty for no limit.`}
                value={limit.tokens === null ? "" : String(limit.tokens)}
                onSave={(text) =>
                  change("limit", () =>
                    setChatLimit(id, { ...limit, tokens: amountIn(text, true) }, host),
                  )
                }
              />
              {tellsCost ? (
                <SavingField
                  optional
                  number
                  label="Dollars"
                  hint={`${spent.cost_usd === null ? "Nothing" : formatCost(spent.cost_usd)} spent so far. Leave it empty for no limit.`}
                  value={limit.cost_usd === null ? "" : String(limit.cost_usd)}
                  onSave={(text) =>
                    change("limit", () =>
                      setChatLimit(id, { ...limit, cost_usd: amountIn(text) }, host),
                    )
                  }
                />
              ) : (
                <Text size="meta" tone="muted" className="px-1">
                  This agent doesn’t say what it costs, so only tokens can be limited.
                </Text>
              )}
            </View>
          </Part>
        </>
      )}
    </BuildList>
  );
}

/** What was typed as an amount. Empty takes the limit away. */
function amountIn(text: string, whole?: boolean) {
  if (!text) return null;
  const amount = Number(text.replace(",", "."));
  if (!Number.isFinite(amount) || amount <= 0)
    throw new Error("Type a number above zero, or leave it empty.");
  return whole ? Math.round(amount) : amount;
}

function Waiting({
  wait,
  held,
  onCancel,
}: {
  wait: ChatWait;
  held: boolean;
  onCancel: () => void;
}) {
  const chat = useStore((state) =>
    wait.kind === "chat"
      ? state.conversations.find((item) => item.id === wait.chat)?.title
      : undefined,
  );
  const [icon, what] =
    wait.kind === "time"
      ? ([Clock, wait.due_at ? `Until ${when(wait.due_at)}` : "A set time"] as const)
      : wait.kind === "command"
        ? ([
            SquareTerminal,
            `${wait.command}${wait.ends_by ? `, until ${when(wait.ends_by)} at most` : ""}`,
          ] as const)
        : ([
            MessagesSquare,
            chat ? `Until “${chat}” is done` : "Until another chat is done",
          ] as const);
  return (
    <GroupRow
      icon={icon}
      label={wait.note || what}
      line={wait.note ? what : undefined}
      lines={3}
      end={<IconButton label="Stop waiting for this" icon={X} disabled={held} onPress={onCancel} />}
    />
  );
}

function Loop({ loop, doing, onStop }: { loop: ChatLoop; doing?: string; onStop: () => void }) {
  const running = loop.state === "running";
  return (
    <Part title="Repeats">
      <View className="gap-2 px-4 pb-1">
        <Text numberOfLines={6}>{loop.prompt}</Text>
        <Badge label={running ? "Running" : "Ended"} tone={running ? "blue" : undefined} />
        {loop.why ? (
          <Text size="meta" tone="muted">
            {loop.why}
          </Text>
        ) : null}
      </View>
      <RowGroup>
        <GroupRow label="How often" value={loopPace(loop.every_minutes)} />
        <GroupRow label="Round" value={String(loop.round)} />
        {running && loop.next_at ? <GroupRow label="Next" value={when(loop.next_at)} /> : null}
        {running && loop.until ? <GroupRow label="Until" value={when(loop.until)} /> : null}
      </RowGroup>
      {running ? (
        <Button
          size="lg"
          label="Stop repeating"
          busy={doing === "loop"}
          disabled={Boolean(doing)}
          className="mx-3 mt-2"
          onPress={onStop}
        />
      ) : null}
    </Part>
  );
}

const goals: Record<ChatGoalState, { label: string; tone?: ItemTone }> = {
  active: { label: "Working on it", tone: "blue" },
  paused: { label: "Paused" },
  reached: { label: "Reached", tone: "green" },
  blocked: { label: "Stuck", tone: "amber" },
  used_up: { label: "Used up its tokens", tone: "amber" },
};

function Goal({
  goal,
  doing,
  onPause,
  onResume,
  onClear,
}: {
  goal: ChatGoal;
  doing?: string;
  onPause: () => void;
  onResume: () => void;
  onClear: () => void;
}) {
  const goes = goal.state === "active";
  return (
    <Part title="Goal">
      <View className="gap-2 px-4 pb-1">
        <Text numberOfLines={8}>{goal.objective}</Text>
        <Badge
          {...(goes && goal.waiting
            ? { label: "Waiting", tone: "amber" as const }
            : goals[goal.state])}
        />
        {goal.why ? (
          <Text size="meta" tone="muted">
            {goal.why}
          </Text>
        ) : null}
      </View>
      <RowGroup>
        <GroupRow
          label="Tokens"
          value={
            goal.token_budget
              ? `${formatTokens(goal.tokens)} of ${formatTokens(goal.token_budget)}`
              : formatTokens(goal.tokens)
          }
        />
        <GroupRow label="Turns" value={String(goal.turns)} />
        <GroupRow label="Time" value={tookText(goal.seconds * 1000)} />
      </RowGroup>
      <ButtonPair className="mt-2 px-3">
        {[
          <Button
            key="clear"
            size="lg"
            label={goal.state === "reached" ? "Clear" : "Stop the goal"}
            busy={doing === "clear"}
            disabled={Boolean(doing)}
            onPress={onClear}
          />,
          ...(goes
            ? [
                <Button
                  key="pause"
                  size="lg"
                  label="Pause"
                  busy={doing === "pause"}
                  disabled={Boolean(doing)}
                  onPress={onPause}
                />,
              ]
            : goal.state === "reached"
              ? []
              : [
                  <Button
                    key="resume"
                    size="lg"
                    variant="primary"
                    label="Go on"
                    busy={doing === "resume"}
                    disabled={Boolean(doing)}
                    onPress={onResume}
                  />,
                ]),
        ]}
      </ButtonPair>
    </Part>
  );
}
