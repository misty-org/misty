import {
  answerInSwarm,
  changeSwarm,
  COORDINATOR,
  decideInSwarm,
  pauseSwarm,
  resumeSwarm,
  stopSwarm,
  swarmAsks,
  swarmResult,
  swarmState,
  type SwarmAsk,
  type SwarmDetails,
  type SwarmResult,
} from "@misty/agent-kit/build/swarms";
import { formatTokens } from "@misty/agent-kit/conversation/chatUsage";
import {
  Button,
  ButtonPair,
  GroupRow,
  Notice,
  QuestionPanel,
  RowGroup,
  StateMark,
  Text,
  TextField,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { MessagesSquare, SquareTerminal } from "lucide-react-native";
import { useState } from "react";
import { ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { SavingField } from "@/features/bots/SavingField";
import { useDoing } from "@/state/asked";
import { useBuild } from "@/state/buildFollow";
import { useStore } from "@/state/store";
import { AskedPage } from "@/features/build/repository/AskedPage";
import type { Pages } from "@/app/shell/pages";
import { ApprovalAsk, QuestionAsk } from "@/features/build/Asks";
import { Part } from "@/features/build/chat_work/BuildPage";
import { MessageSheet, type MessageTo } from "./MessageSheet";
import {
  partIsOver,
  partMark,
  partTitle,
  partWords,
  swarmLine,
  swarmMark,
  whenText,
} from "./swarmWords";

/** One swarm: what waits for the person, its chats and how each stands, and what it brought together. */
export function SwarmScreen({ route, navigation }: NativeStackScreenProps<Pages, "Swarm">) {
  const { computerId, swarmId } = route.params;
  const computer = useStore((state) => state.computers.find((item) => item.id === computerId));
  const { bottom } = useSafeAreaInsets();
  const about = { swarm: swarmId };
  const asked = useBuild(computer, "swarms", swarmId, async (host) => {
    const [swarm, asks, result] = await Promise.all([
      swarmState(about, host),
      swarmAsks(about, host),
      swarmResult(about, host),
    ]);
    return { swarm, asks, result };
  });
  const { doing, problem, run } = useDoing();
  const [to, setTo] = useState<MessageTo>();
  const change = (name: string, work: () => Promise<unknown>) =>
    void run(name, async () => {
      await work();
      asked.reload();
    });
  const open = (id: string) => navigation.navigate("Conversation", { id });
  return (
    <>
      <AskedPage
        title={asked.answer?.swarm.title || "Swarm"}
        line={computer?.name}
        onBack={navigation.goBack}
        label="Reading the swarm"
        computer={computer}
        nowhere="Its computer was removed"
        asked={asked}
        problem={problem}
      >
        {({ swarm, asks, result }) => {
          const runs = swarm.state === "running";
          const over = swarm.state === "finished" || swarm.state === "stopped";
          const busy = Boolean(doing);
          // A chat whose part is over has nothing left to do with it, and one that didn't start has nobody to read it.
          const reached = swarm.plan.filter(
            (part) => part.conversation && part.started && !partIsOver(part),
          );
          return (
            <ScrollView
              className="flex-1"
              keyboardShouldPersistTaps="handled"
              automaticallyAdjustKeyboardInsets
              contentContainerClassName="w-full max-w-3xl self-center gap-4 pt-3"
              contentContainerStyle={{ paddingBottom: bottom + 18, flexGrow: 1 }}
            >
              <View className="gap-2 px-4">
                <View className="flex-row items-center gap-2">
                  <StateMark state={swarmMark(swarm)} />
                  <Text size="meta" tone="muted" className="shrink">
                    {swarmLine(swarm)}
                  </Text>
                </View>
                <Text numberOfLines={8}>{swarm.goal}</Text>
              </View>
              {swarm.why ? <Notice message={swarm.why} className="mx-3" /> : null}
              {asks.length ? (
                <Part title="Waits for you" count={asks.length}>
                  <View className="gap-3">
                    {asks.map((ask) => (
                      <Ask
                        key={`${ask.kind} ${ask.id}`}
                        ask={ask}
                        swarm={swarm}
                        host={computerId}
                        onAnswered={asked.reload}
                        onOpen={open}
                      />
                    ))}
                  </View>
                </Part>
              ) : null}
              {swarm.state === "apart" ? null : (
                <View className="gap-2 px-3">
                  <Button
                    size="lg"
                    label="Message everyone"
                    disabled={busy}
                    onPress={() =>
                      setTo({
                        title: "Message everyone",
                        line: reached.length
                          ? `Goes to the coordinator and ${reached.length === 1 ? "the 1 chat" : `the ${reached.length} chats`} at work. Chats that start later don’t get it.`
                          : "No other chat is at work, so it goes to the coordinator.",
                        conversations: [
                          ...new Set([
                            swarm.coordinator,
                            ...reached.map((part) => part.conversation),
                          ]),
                        ],
                      })
                    }
                  />
                  <ButtonPair>
                    {[
                      ...(over
                        ? []
                        : [
                            <Button
                              key="stop"
                              size="lg"
                              label="Stop all"
                              busy={doing === "stop"}
                              disabled={busy}
                              onPress={() => change("stop", () => stopSwarm(about, computerId))}
                            />,
                          ]),
                      runs ? (
                        <Button
                          key="pause"
                          size="lg"
                          label="Pause"
                          busy={doing === "pause"}
                          disabled={busy}
                          onPress={() => change("pause", () => pauseSwarm(about, computerId))}
                        />
                      ) : (
                        <Button
                          key="resume"
                          size="lg"
                          variant="primary"
                          label="Go on"
                          busy={doing === "resume"}
                          disabled={busy}
                          onPress={() => change("resume", () => resumeSwarm(about, computerId))}
                        />
                      ),
                    ]}
                  </ButtonPair>
                  {runs ? (
                    <Text size="meta" tone="muted" className="px-1">
                      Pause lets each chat finish its turn. Stop ends them all at once.
                    </Text>
                  ) : null}
                </View>
              )}
              <Part title="Chats" count={swarm.plan.length + 1}>
                <RowGroup>
                  <GroupRow
                    icon={MessagesSquare}
                    label="Coordinator"
                    line={[
                      swarm.coordinator_rests
                        ? "You stopped it. It goes on when you write to it"
                        : "Plans the work and tells the others",
                      swarm.coordinator_tokens
                        ? `${formatTokens(swarm.coordinator_tokens)} tokens`
                        : "",
                    ]
                      .filter(Boolean)
                      .join(". ")}
                    lines={2}
                    onPress={() =>
                      navigation.navigate("SwarmPart", { computerId, swarmId, part: COORDINATOR })
                    }
                  />
                  {swarm.plan.map((part) => (
                    <GroupRow
                      key={part.id}
                      face={<StateMark state={partMark(part)} />}
                      label={part.title}
                      line={partWords(part, swarm.plan)}
                      lines={3}
                      onPress={() =>
                        navigation.navigate("SwarmPart", { computerId, swarmId, part: part.id })
                      }
                    />
                  ))}
                </RowGroup>
              </Part>
              <Result result={result} swarm={swarm} />
              <Part title="Limit">
                <View className="px-3">
                  <SavingField
                    optional
                    number
                    label="Tokens for all chats together"
                    hint={`${formatTokens(swarm.tokens)} used so far. Leave it empty for no limit.`}
                    value={swarm.token_limit === null ? "" : String(swarm.token_limit)}
                    onSave={(text) =>
                      change("limit", () => {
                        const limit = text ? Math.round(Number(text.replace(",", "."))) : null;
                        if (limit !== null && !(limit > 0))
                          throw new Error("Type a number above zero, or leave it empty.");
                        return changeSwarm({ ...about, token_limit: limit }, computerId);
                      })
                    }
                  />
                </View>
              </Part>
            </ScrollView>
          );
        }}
      </AskedPage>
      <MessageSheet to={to} onClose={() => setTo(undefined)} />
    </>
  );
}

const checkWords = { passed: "Passed", failed: "Failed", not_run: "Didn’t run" } as const;

function Result({ result, swarm }: { result: SwarmResult; swarm: SwarmDetails }) {
  if (!result.summary && !result.checks.length && !result.branch) return null;
  return (
    <Part title="Result">
      {result.summary ? (
        <View className="gap-2 px-4 pb-1">
          <Text selectable>{result.summary}</Text>
          {result.not_checked ? (
            <Text size="meta" tone="waiting">{`Not checked: ${result.not_checked}`}</Text>
          ) : null}
        </View>
      ) : null}
      <RowGroup
        note={
          result.branch
            ? "It stays on this branch until you merge it. Misty doesn’t push it."
            : undefined
        }
      >
        {result.branch ? <GroupRow label="Branch" line={result.branch} /> : null}
        {result.branch ? (
          <GroupRow
            label="Chats joined"
            value={`${swarm.plan.filter((part) => part.joined).length} of ${swarm.plan.length}`}
          />
        ) : null}
        {result.checks.map((check) => (
          <GroupRow
            key={check.command}
            icon={SquareTerminal}
            label={check.command}
            // The end of what a failed check wrote says what is wrong.
            line={
              check.state === "failed" && check.output
                ? check.output.trim().slice(-300)
                : whenText(check.at)
            }
            lines={6}
            value={checkWords[check.state]}
            tone={
              check.state === "failed" ? "danger" : check.state === "passed" ? "done" : undefined
            }
          />
        ))}
      </RowGroup>
    </Part>
  );
}

/** Something that waits for the person. What an agent asks is answered as it is in its own chat. */
function Ask({
  ask,
  swarm,
  host,
  onAnswered,
  onOpen,
}: {
  ask: SwarmAsk;
  swarm: SwarmDetails;
  host: string;
  onAnswered: () => void;
  onOpen: (conversation: string) => void;
}) {
  const from = partTitle(ask.part, swarm.plan);
  if (ask.kind === "decision")
    return (
      <Decision
        ask={ask}
        from={from}
        onAnswer={async (answer) => {
          await decideInSwarm({ swarm: swarm.id, id: ask.id, answer }, host);
          onAnswered();
        }}
      />
    );
  const { conversation } = ask;
  const answer = async (given: Parameters<typeof answerInSwarm>[0]["answer"]) => {
    await answerInSwarm({ swarm: swarm.id, conversation, id: ask.id, answer: given }, host);
    onAnswered();
  };
  const base = {
    id: ask.id,
    threadId: conversation,
    turnId: conversation,
    ordinal: 0,
    status: "waiting" as const,
    requestId: ask.id,
  };
  const card =
    ask.kind === "approval" && ask.asked ? (
      <ApprovalAsk item={{ ...base, type: "approval_request", ...ask.asked }} onAnswer={answer} />
    ) : ask.kind === "question" && ask.asked ? (
      <QuestionAsk
        item={{ ...base, type: "input_request", questions: ask.asked }}
        engine={
          swarm.plan.find((part) => part.conversation === conversation)?.engine ??
          swarm.coordinator_engine
        }
        onAnswer={answer}
      />
    ) : (
      <QuestionPanel
        title={
          ask.kind === "misty" && ask.text
            ? ask.text
            : "It asks something that is too long to show here."
        }
        actions={
          <Button
            size="lg"
            variant="primary"
            label="Open the chat"
            onPress={() => onOpen(conversation)}
          />
        }
      />
    );
  return (
    <View className="gap-1">
      <Text size="meta" tone="muted" className="px-4">
        {from}
      </Text>
      {card}
    </View>
  );
}

function Decision({
  ask,
  from,
  onAnswer,
}: {
  ask: Extract<SwarmAsk, { kind: "decision" }>;
  from: string;
  onAnswer: (answer: string) => Promise<void>;
}) {
  const [own, setOwn] = useState("");
  const { doing, problem, run } = useDoing();
  const answer = (words: string) => void run(words, () => onAnswer(words.trim()));
  return (
    <QuestionPanel
      title={ask.text}
      line={from}
      aside={whenText(ask.at)}
      error={problem}
      actions={
        <>
          {ask.options.map((option) => (
            <Button
              key={option}
              size="lg"
              label={option}
              busy={doing === option}
              disabled={Boolean(doing)}
              onPress={() => answer(option)}
            />
          ))}
          {own.trim() ? (
            <Button
              size="lg"
              variant="primary"
              label="Answer"
              busy={doing === own}
              disabled={Boolean(doing)}
              onPress={() => answer(own)}
            />
          ) : null}
        </>
      }
    >
      <TextField
        label={ask.options.length ? "Something else" : "Your answer"}
        value={own}
        editable={!doing}
        onChangeText={setOwn}
      />
    </QuestionPanel>
  );
}
