import type { RequestAnswer } from "@misty/agent-kit/host/hostTypes";
import { planWaiting, questionWaiting } from "@misty/agent-kit/turns/turnView";
import { AgentLogo, Icon, Notice, Press, Spinner, Text } from "@misty-ui/mobile";
import { ChevronRight } from "lucide-react-native";
import { useEffect } from "react";
import { View } from "react-native";
import { shortTime } from "@/features/spaces/chats/time";
import { usePlace, useStore } from "@/state/store";
import { lineOf, readTurn } from "@/state/turnReading";
import type { Conversation } from "@/state/types";
import { ApprovalAsk, QuestionAsk } from "@/features/build/Asks";

/** A chat whose agent waits, with what it asks answered right here. A plan is read in its chat. */
export function WaitingChat({ conversation, onOpen }: { conversation: Conversation; onOpen: () => void }) {
  const { id, turns, loaded, problem, updated_at: updated } = conversation;
  const load = useStore((state) => state.load);
  const answer = useStore((state) => state.answer);
  const { workspace, computer } = usePlace(conversation);
  // The list says that it waits, and only the chat itself what for.
  useEffect(() => void load(id), [id, load, updated]);
  const last = turns.at(-1);
  const reading = last && readTurn(last);
  const approval = reading?.live ? reading.body.approvals[0] : undefined;
  const question = reading?.live ? reading.view?.questions.find(questionWaiting) : undefined;
  const plan = reading?.live && planWaiting(reading.view?.plan);
  const say = (requestId: string) => (said: RequestAnswer) => answer(id, last?.run.id ?? "", requestId, said);
  const unreachable = computer?.online ? undefined : `${computer?.name ?? "Its computer"} is asleep or offline. You can answer when it’s back.`;
  return (
    <View className="gap-1 pb-3">
      <Press scrolls accessibilityHint="Opens the chat" wash="bg-row-active" className="flex-row items-center gap-3 px-4 py-2" onPress={onOpen}>
        <AgentLogo agent={conversation.engine_id} size={21} />
        <View className="min-w-0 flex-1">
          <Text oneLine tone="bright" weight="medium">{conversation.title}</Text>
          <Text oneLine size="caption" tone="muted">{[workspace?.name, computer?.name, shortTime(Date.parse(updated))].filter(Boolean).join(" · ")}</Text>
        </View>
        <Icon icon={ChevronRight} size="detail" color="cream-muted" />
      </Press>
      {approval ? (
        <ApprovalAsk key={approval.requestId} item={approval} unreachable={unreachable} onAnswer={say(approval.requestId)} />
      ) : question ? (
        <QuestionAsk key={question.requestId} item={question} engine={conversation.engine_id} unreachable={unreachable} onAnswer={say(question.requestId)} />
      ) : problem ? (
        <Notice tone="error" message={problem} action={{ label: "Try again", onPress: () => void load(id) }} className="mx-3" />
      ) : plan ? (
        <Notice message="It has a plan for you to read." action={{ label: "Open", onPress: onOpen }} className="mx-3" />
      ) : loaded ? (
        <Text size="meta" tone="waiting" className="px-4">{lineOf(conversation, computer?.name)}</Text>
      ) : (
        <View className="px-4 py-2"><Spinner label="Reading what it asks" /></View>
      )}
    </View>
  );
}
