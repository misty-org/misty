import { parseBotWorkspaceId } from "@misty/agent-kit/bots/botIdentity";
import { EmptyState, PageHeader, PaneLoading } from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { useEffect, useState } from "react";
import { View } from "react-native";
import { BotThread } from "@/features/bots/BotThread";
import { useOpenQuestions } from "@/features/bots/openQuestions";
import { QuestionBlock } from "@/features/bots/QuestionBlock";
import { useBots } from "@/state/botStore";
import { useStore } from "@/state/store";
import type { Conversation } from "@/state/types";
import type { Pages, PagesNavigation } from "@/app/shell/pages";
import { Transcript } from "./Transcript";

export function ConversationScreen({
  route,
  navigation,
}: NativeStackScreenProps<Pages, "Conversation">) {
  const { id } = route.params;
  const conversation = useStore((state) => state.conversations.find((item) => item.id === id));
  const botId = parseBotWorkspaceId(conversation?.workspace_id ?? "");
  // An agent that a Bot just started has a chat this phone may not have heard of.
  const [looked, setLooked] = useState<string>();
  const unknown = !conversation;
  useEffect(() => {
    if (unknown)
      void useStore
        .getState()
        .loadList()
        .finally(() => setLooked(id));
  }, [id, unknown]);
  return (
    <View className="flex-1 bg-charcoal-bg">
      {!conversation ? (
        <>
          <PageHeader title="Conversation" onBack={navigation.goBack} />
          {looked === id ? (
            <EmptyState title="This conversation was archived" />
          ) : (
            <PaneLoading label="Opening the conversation" />
          )}
        </>
      ) : botId ? (
        <BotThread key={id} id={botId} conversation={conversation} navigation={navigation} />
      ) : (
        <AgentThread key={id} conversation={conversation} navigation={navigation} />
      )}
    </View>
  );
}

/** What an agent asks through the rules of a page is answered here too, before it goes on. */
function AgentThread({
  conversation,
  navigation,
}: {
  conversation: Conversation;
  navigation: PagesNavigation;
}) {
  const questions = useBots((state) => state.questions);
  const [question] = useOpenQuestions(
    questions.filter((item) => !item.bot_id && item.session_id === conversation.id),
  );
  return (
    <Transcript
      conversation={conversation}
      navigation={navigation}
      ask={question && <QuestionBlock key={question.id} question={question} />}
    />
  );
}
