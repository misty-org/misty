import {
  answersFor,
  questionDetails,
  signInPlace,
  type BotAnswer,
} from "@misty/agent-kit/bots/botAnswers";
import type { BotApprovalQuestion } from "@misty/agent-kit/bots/botJobTypes";
import { engineName } from "@misty/agent-kit/engines/engineNames";
import { AgentLogo, ActionSheet, Badge, Button, QuestionPanel, Text } from "@misty-ui/mobile";
import { useMemo, useState } from "react";
import { ScrollView, View } from "react-native";
import { useDoing } from "@/state/asked";
import { useBots } from "@/state/botStore";
import { useDeviceTrust } from "@/state/deviceTrustStore";
import { useStore } from "@/state/store";
import { say } from "@/features/settings/notices/passing";
import {
  availableAgentsOnComputer,
  changeAgentFollowUp,
  chosenEngineOfQuestion,
} from "./agentChoice";
import { useDeviceName } from "./names";

/** One thing a Bot or an agent asks, answered right where it shows. Every answer is confirmed with the person's face, finger or code. */
export function QuestionBlock({
  question,
  onOpen,
}: {
  question: BotApprovalQuestion;
  /** Opens the chat it comes from. Left out in that chat. */ onOpen?: () => void;
}) {
  const bot = useBots((state) => state.bots.find((item) => item.id === question.bot_id));
  const devices = useDeviceTrust((state) => state.devices);
  const conversationDeviceId = useStore(
    (state) => state.conversations.find((item) => item.id === question.session_id)?.device_id,
  );
  const nameOf = useDeviceName();
  const { doing, problem, run } = useDoing();
  const [changingAgent, setChangingAgent] = useState(false);

  const deviceId = bot?.default_device_id || conversationDeviceId || "";
  const device = devices.find((item) => item.device_id === deviceId);
  const chosenEngine = useMemo(() => chosenEngineOfQuestion(question), [question]);
  const agentOptions = useMemo(
    () => (chosenEngine ? availableAgentsOnComputer(device, chosenEngine) : []),
    [chosenEngine, device],
  );
  const canChangeAgent = Boolean(chosenEngine && agentOptions.length > 1);

  const answer = (value: BotAnswer) =>
    void run(value, () => useBots.getState().answerQuestion(question.id, value));
  const changeAgent = (nextEngineId: string) =>
    void run("change-agent", async () => {
      await useBots.getState().answerQuestion(question.id, "refused");
      const text = changeAgentFollowUp(nextEngineId, { previousEngineId: chosenEngine });
      if (question.bot_id) {
        const conversationId = question.session_id || bot?.thread_id;
        if (conversationId)
          await useBots.getState().tell(conversationId, { text, interrupt: true });
      } else if (question.session_id) {
        await useStore.getState().send(question.session_id, { text });
      }
      say({
        id: `agent-choice:${question.id}`,
        message: `Switched agent to ${engineName(nextEngineId)}`,
      });
    });

  const button = (value: BotAnswer, label: string, primary = false) => (
    <Button
      key={value}
      label={label}
      variant={primary ? "primary" : "secondary"}
      busy={doing === value}
      disabled={Boolean(doing)}
      onPress={() => answer(value)}
    />
  );
  const { kind, taint_sources: read } = question;
  const signIn = kind === "sign_in";
  const { origin, site } = signInPlace(question);
  const computer = bot?.default_device_id ? nameOf(bot.default_device_id) : "the Bot’s computer";
  const from = question.from.map((source) => source.name).filter(Boolean);
  const lines = signIn ? [] : questionDetails(question);
  return (
    <>
      <QuestionPanel
        title={question.summary || question.action}
        aside={onOpen ? (bot?.name ?? "Your agent") : undefined}
        // Nobody signs in through the phone: a Bot's sign-ins stay on its computer.
        line={
          !signIn
            ? undefined
            : origin
              ? `Open Misty on ${computer} to sign in to ${site}. It can’t be done from here.`
              : "Misty wasn’t told which website this is, so there is no page to open. Skip it, and ask again."
        }
        error={problem}
        actions={
          <>
            {onOpen ? <Button variant="quiet" label="Open chat" onPress={onOpen} /> : null}
            {button("refused", signIn ? "Skip" : "Don’t allow")}
            {signIn
              ? null
              : answersFor(question)
                  .map(({ value, label }, at) => button(value, label, at === 0))
                  .reverse()}
          </>
        }
      >
        {chosenEngine ? (
          <View className="flex-row items-center justify-between gap-2 px-0.5">
            <View className="min-w-0 flex-1 flex-row items-center gap-2">
              <AgentLogo agent={chosenEngine} size={18} />
              <Text oneLine size="meta" tone="bright" weight="medium">
                {engineName(chosenEngine)}
              </Text>
            </View>
            {canChangeAgent ? (
              <Button
                size="sm"
                variant="quiet"
                label="Change agent"
                busy={doing === "change-agent"}
                disabled={Boolean(doing)}
                onPress={() => setChangingAgent(true)}
              />
            ) : null}
          </View>
        ) : null}
        {from.length ? (
          <Text
            size="meta"
            tone="muted"
            className="px-0.5"
          >{`This would take something from ${from.join(", ")} outside.`}</Text>
        ) : null}
        {read.length ? (
          <View className="flex-row flex-wrap items-center gap-1.5 px-0.5">
            <Text size="meta" tone="muted">
              It has read
            </Text>
            {read.map((source) => (
              <Badge key={source} label={source} tone="amber" />
            ))}
          </View>
        ) : null}
        {lines.length ? (
          <ScrollView
            nestedScrollEnabled
            className="max-h-40"
            contentContainerClassName="gap-1.5 px-0.5"
          >
            {lines.map(({ label, value }) => (
              <View key={label}>
                <Text size="caption" tone="muted">
                  {label}
                </Text>
                <Text selectable size="meta">
                  {value}
                </Text>
              </View>
            ))}
          </ScrollView>
        ) : null}
      </QuestionPanel>
      <ActionSheet
        open={changingAgent}
        onClose={() => setChangingAgent(false)}
        title="Change agent"
        rows={agentOptions.map((option) => ({
          label: option.name,
          face: <AgentLogo agent={option.id} />,
          selected: option.id === chosenEngine,
          onPress: () => option.id !== chosenEngine && changeAgent(option.id),
        }))}
      />
    </>
  );
}
