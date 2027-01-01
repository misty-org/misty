import { providerProblem } from "@misty/agent-kit/bots/providerStatus";
import type { QueuedMessage } from "@misty/agent-kit/host/queuedMessages";
import { ActionSheet, afterSheet, IconButton, Notice, PageHeader } from "@misty-ui/mobile";
import { useIsFocused } from "@react-navigation/native";
import { Ellipsis, Search, SlidersHorizontal } from "lucide-react-native";
import { useCallback, useEffect, useState } from "react";
import { View } from "react-native";
import { useAgents } from "@/state/agentStore";
import { useDoing } from "@/state/asked";
import { useBot, useBots, useBotSync } from "@/state/botStore";
import { fileOfSent, useDraftFiles } from "@/state/draftFiles";
import { useStore, type Message } from "@/state/store";
import { stateOf } from "@/state/turnReading";
import type { Conversation } from "@/state/types";
import type { PagesNavigation } from "@/app/shell/pages";
import { Closed } from "@/features/build/Closed";
import { Transcript } from "@/features/build/Transcript";
import { BotFace, useBotState } from "./BotRow";
import { JobCards } from "./JobCards";
import { NextMessages } from "./NextMessages";
import { useOpenQuestions } from "./openQuestions";
import { QuestionBlock } from "./QuestionBlock";

/** The chat with a Bot. It lives on one computer, so while that one is off the chat can only be read. */
export function BotThread({
  id,
  conversation,
  navigation,
}: {
  id: string;
  conversation: Conversation;
  navigation: PagesNavigation;
}) {
  useBotSync(id);
  const { bot, computer, agent, questions: asked, jobs } = useBot(id);
  const questions = useOpenQuestions(
    asked.filter((question) => question.session_id === conversation.id),
  );
  const face = useBotState(bot);
  const talk = useBots((state) => state.conversations.find((item) => item.id === conversation.id));
  const running = useBots((state) => state.runs.some((run) => run.session_id === conversation.id));
  const news = useBots((state) =>
    state.waiting.some(
      (item) =>
        item.conversation_id === conversation.id &&
        (item.kind === "finished" || item.kind === "failed"),
    ),
  );
  const { doing, problem, run } = useDoing();
  const [step, setStep] = useState<"menu" | "find">();
  const name = bot?.name ?? "This Bot";
  const state = stateOf(conversation);
  const working = running || state === "working" || state === "waiting";
  const { tell, stopConversation, readConversation, probe } = useBots.getState();
  const { unsend } = useStore.getState();

  // What comes in while it is open is read too.
  const unread = useIsFocused() && (Boolean(talk?.unread) || news);
  useEffect(() => {
    if (unread) void readConversation(conversation.id).catch(() => undefined);
  }, [conversation.id, readConversation, unread]);

  const send = useCallback(
    ({ text, attachments }: Message) => tell(conversation.id, { text, attachments }),
    [conversation.id, tell],
  );

  const tellNow = (message: QueuedMessage) =>
    void run(message.id, async () => {
      await unsend(conversation.id, message.id);
      const { text, attachments } = message;
      await tell(conversation.id, {
        text,
        ...(attachments.length ? { attachments } : {}),
        interrupt: true,
      }).catch((reason: unknown) => {
        // It must not be lost, so it goes back to the message box.
        const { drafts, write } = useAgents.getState();
        write(conversation.id, [text, drafts[conversation.id]].filter(Boolean).join("\n\n"));
        const { byDraft, put } = useDraftFiles.getState();
        put(conversation.id, [...attachments.map(fileOfSent), ...(byDraft[conversation.id] ?? [])]);
        throw reason;
      });
    });

  const settings = () => navigation.navigate("Bot", { id });
  const unsure =
    computer?.online && bot ? providerProblem(agent, bot.provider, computer.name) : null;
  const closed = !bot ? (
    <Closed line="This Bot was deleted. What you said stays here to read." />
  ) : !bot.default_device_id ? (
    <Closed
      line={`${name} has no computer. Choose one in its settings.`}
      action={{ label: "Settings", onPress: settings }}
    />
  ) : !computer?.online ? (
    <Closed
      line={`${computer?.name ?? "Its computer"} is off, so ${name} is offline. You can write when it is back on.`}
    />
  ) : bot.requires_reconfirm ? (
    <Closed
      line={`Confirm ${name} on this device before it works again.`}
      action={{
        label: "Confirm",
        busy: doing === "confirm",
        onPress: () =>
          void run("confirm", () => useBots.getState().changeBot(bot, {}, `Confirm ${name}`)),
      }}
    />
  ) : unsure ? (
    <Closed
      line={unsure}
      action={{
        label: "Check again",
        busy: doing === "check",
        onPress: () => void run("check", () => probe(computer.id, true)),
      }}
    />
  ) : undefined;

  return (
    <>
      <Transcript
        conversation={conversation}
        navigation={navigation}
        ask={
          questions.length || problem ? (
            <View className="gap-2">
              {problem ? <Notice tone="error" message={problem} className="mx-3" /> : null}
              {questions[0] ? (
                <QuestionBlock key={questions[0].id} question={questions[0]} />
              ) : null}
            </View>
          ) : undefined
        }
        bot={{
          name,
          header: (
            <PageHeader
              title={name}
              line={computer?.name}
              leading={bot && <BotFace bot={bot} state={face} />}
              onBack={navigation.goBack}
              onPress={bot ? settings : undefined}
              actions={
                <IconButton label="Chat actions" icon={Ellipsis} onPress={() => setStep("menu")} />
              }
            />
          ),
          intro: bot?.card.job || "Say hello.",
          closed,
          next: (
            <NextMessages
              messages={conversation.queued}
              working={working && !closed}
              busy={doing}
              onTell={tellNow}
              onRemove={(message) =>
                void run(message.id, () => unsend(conversation.id, message.id))
              }
            />
          ),
          after: (runId) => {
            const job = jobs.find((item) => item.id === runId);
            return bot && job ? <JobCards bot={bot} job={job} navigation={navigation} /> : null;
          },
          send,
          onStop: working ? () => stopConversation(conversation.id) : undefined,
          finding: step === "find",
          onFound: () => setStep(undefined),
        }}
      />
      <ActionSheet
        open={step === "menu"}
        onClose={() => setStep(undefined)}
        label="Chat actions"
        rows={[
          { label: "Find in chat", icon: Search, onPress: () => afterSheet(() => setStep("find")) },
          ...(bot
            ? [{ label: `Settings of ${name}`, icon: SlidersHorizontal, onPress: settings }]
            : []),
        ]}
      />
    </>
  );
}
