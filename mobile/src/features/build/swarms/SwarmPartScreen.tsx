import {
  COORDINATOR,
  startSwarmPart,
  stopSwarmPart,
  swarmPart,
  swarmState,
} from "@misty/agent-kit/build/swarms";
import { formatTokens } from "@misty/agent-kit/conversation/chatUsage";
import { ENGINE_NAMES, type EngineId } from "@misty/agent-kit/engines/engineNames";
import {
  AgentLogo,
  Button,
  ButtonPair,
  GroupRow,
  Notice,
  RowGroup,
  StateMark,
  Text,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { MessagesSquare } from "lucide-react-native";
import { useState } from "react";
import { ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useDoing } from "@/state/asked";
import { useBuild } from "@/state/buildFollow";
import { useStore } from "@/state/store";
import { AskedPage } from "@/features/build/repository/AskedPage";
import type { Pages } from "@/app/shell/pages";
import { Part } from "@/features/build/chat_work/BuildPage";
import { MessageSheet, type MessageTo } from "./MessageSheet";
import { partIsOver, partMark, partTitle, partWords, whenText } from "./swarmWords";

/** One chat of a swarm: its part of the work, how that stands, and what it reported. */
export function SwarmPartScreen({ route, navigation }: NativeStackScreenProps<Pages, "SwarmPart">) {
  const { computerId, swarmId, part: partId } = route.params;
  const computer = useStore((state) => state.computers.find((item) => item.id === computerId));
  const { bottom } = useSafeAreaInsets();
  const about = { swarm: swarmId, part: partId };
  const plans = partId === COORDINATOR;
  const asked = useBuild(computer, "swarms", `${swarmId} ${partId}`, async (host) => {
    const [swarm, details] = await Promise.all([
      swarmState({ swarm: swarmId }, host),
      plans ? null : swarmPart(about, host),
    ]);
    return { swarm, details };
  });
  const { doing, problem, run } = useDoing();
  const [to, setTo] = useState<MessageTo>();
  const change = (name: string, work: () => Promise<unknown>) =>
    void run(name, async () => {
      await work();
      asked.reload();
    });
  const title = asked.answer ? partTitle(partId, asked.answer.swarm.plan) : "Chat";
  return (
    <>
      <AskedPage
        title={title}
        line={asked.answer?.swarm.title}
        onBack={navigation.goBack}
        label="Reading the chat"
        computer={computer}
        nowhere="Its computer was removed"
        asked={asked}
        problem={problem}
      >
        {({ swarm, details }) => {
          const conversation = plans ? swarm.coordinator : (details?.conversation ?? "");
          const over = details ? partIsOver(details) : false;
          const agent = details?.engine ?? swarm.coordinator_engine;
          return (
            <ScrollView
              className="flex-1"
              contentContainerClassName="w-full max-w-3xl self-center gap-4 pt-3"
              contentContainerStyle={{ paddingBottom: bottom + 18, flexGrow: 1 }}
            >
              {details ? (
                <View className="gap-2 px-4">
                  <View className="flex-row items-center gap-2">
                    <StateMark state={partMark(details)} />
                    <Text size="meta" tone="muted" className="shrink">
                      {partWords(details, swarm.plan)}
                    </Text>
                  </View>
                  {details.work ? <Text selectable>{details.work}</Text> : null}
                </View>
              ) : (
                <Text tone="muted" className="px-4">
                  {swarm.coordinator_rests
                    ? "You stopped it. It goes on when you write to it."
                    : "It plans the work, starts the other chats and brings their work together."}
                </Text>
              )}
              <View className="gap-2 px-3">
                {conversation ? (
                  <Button
                    size="lg"
                    label="Message"
                    disabled={Boolean(doing)}
                    onPress={() =>
                      setTo({
                        title: `Message ${title}`,
                        line: over
                          ? "Its part of the work is over, so it only answers you. Start again gives it its part back."
                          : undefined,
                        conversations: [conversation],
                      })
                    }
                  />
                ) : (
                  <Notice message="It didn’t start yet, so there is no chat to write in. Tell the coordinator instead." />
                )}
                {details && swarm.state !== "apart" ? (
                  <ButtonPair>
                    {[
                      over || details.state === "held" ? (
                        <Button
                          key="start"
                          size="lg"
                          label={over ? "Start again" : "Go on now"}
                          busy={doing === "start"}
                          disabled={Boolean(doing)}
                          onPress={() => change("start", () => startSwarmPart(about, computerId))}
                        />
                      ) : (
                        <Button
                          key="stop"
                          size="lg"
                          label="Stop"
                          busy={doing === "stop"}
                          disabled={Boolean(doing)}
                          onPress={() => change("stop", () => stopSwarmPart(about, computerId))}
                        />
                      ),
                    ]}
                  </ButtonPair>
                ) : null}
              </View>
              {details?.report ? (
                <Part
                  title={details.report.outcome === "blocked" ? "Why it can’t go on" : "Report"}
                >
                  <View className="gap-2 px-4 pb-1">
                    <Text selectable>{details.report.summary}</Text>
                    {details.report.not_checked ? (
                      <Text
                        size="meta"
                        tone="waiting"
                      >{`Not checked: ${details.report.not_checked}`}</Text>
                    ) : null}
                    <Text size="meta" tone="muted">
                      {whenText(details.report.at)}
                    </Text>
                  </View>
                </Part>
              ) : null}
              <RowGroup>
                {conversation ? (
                  <GroupRow
                    icon={MessagesSquare}
                    label="Open the chat"
                    onPress={() => navigation.navigate("Conversation", { id: conversation })}
                  />
                ) : null}
                {agent ? (
                  <GroupRow
                    face={<AgentLogo agent={agent} />}
                    label="Agent"
                    value={ENGINE_NAMES[agent as EngineId] ?? agent}
                  />
                ) : null}
                <GroupRow
                  label="Tokens"
                  value={formatTokens(details ? details.tokens : swarm.coordinator_tokens)}
                />
                {details?.branch ? <GroupRow label="Branch" line={details.branch} /> : null}
                {details?.files ? (
                  <GroupRow label="Files only it changes" line={details.files} lines={12} />
                ) : null}
                {details?.strayed ? (
                  <GroupRow
                    label="Files it changed that aren’t its own"
                    line={details.strayed}
                    lines={12}
                  />
                ) : null}
              </RowGroup>
            </ScrollView>
          );
        }}
      </AskedPage>
      <MessageSheet to={to} onClose={() => setTo(undefined)} />
    </>
  );
}
