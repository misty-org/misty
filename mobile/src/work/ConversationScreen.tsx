import {
  ActionSheet,
  Button,
  EmptyState,
  IconButton,
  Mark,
  MessageComposer,
  PageHeader,
  QuestionPanel,
  StateMark,
  Text,
  TurnFold,
} from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import * as Haptics from "expo-haptics";
import { Ellipsis } from "lucide-react-native";
import { useRef, useState } from "react";
import { ScrollView, View, type ScrollViewInstance } from "react-native";
import { KeyboardAvoidingView } from "react-native-keyboard-controller";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { usePlace, useStore } from "@/model/store";
import { engineNames, type Answer, type Approval, type Conversation, type TurnItem } from "@/model/types";
import type { Pages } from "@/shell/pages";

export function ConversationScreen({ route, navigation }: NativeStackScreenProps<Pages, "Conversation">) {
  const conversation = useStore((state) => state.conversations.find((item) => item.id === route.params.id));
  return (
    <View className="flex-1 bg-charcoal-bg">
      {conversation ? (
        <Transcript conversation={conversation} onBack={navigation.goBack} />
      ) : (
        <>
          <PageHeader title="Conversation" onBack={navigation.goBack} />
          <EmptyState title="This conversation was archived" />
        </>
      )}
    </View>
  );
}

function Transcript({ conversation, onBack }: { conversation: Conversation; onBack: () => void }) {
  const { id, items, state, engine } = conversation;
  const { workspace, computer } = usePlace(conversation.workspaceId);
  const { answer, send, stop } = useStore();
  const { bottom } = useSafeAreaInsets();
  const scroller = useRef<ScrollViewInstance>(null);
  // How many items the page last scrolled down for. Opening a fold makes the page taller too, and
  // that must not move what the person is reading.
  const followed = useRef(0);
  const [draft, setDraft] = useState("");
  const waiting = items.findLast((item) => item.type === "approval" && !item.approval.answer);
  return (
    <>
      <PageHeader
        title={conversation.title}
        line={[workspace?.name, conversation.branch, computer?.name].filter(Boolean).join(" · ")}
        onBack={onBack}
      />
      <KeyboardAvoidingView behavior="padding" keyboardVerticalOffset={9 - Math.max(bottom, 13.5)} style={{ flex: 1 }}>
        <ScrollView
          ref={scroller}
          className="flex-1"
          contentContainerClassName="gap-4 px-4 py-4"
          keyboardDismissMode="interactive"
          keyboardShouldPersistTaps="handled"
          onContentSizeChange={() => {
            if (followed.current === items.length) return;
            scroller.current?.scrollToEnd({ animated: followed.current > 0 });
            followed.current = items.length;
          }}
        >
          {items.map((item) => <Item key={item.id} item={item} />)}
        </ScrollView>
        <View style={{ paddingBottom: Math.max(bottom, 13.5) }}>
          {computer && !computer.online ? (
            <View className="mx-3 rounded-xl border-[0.5px] border-charcoal-border-strong bg-composer p-3">
              <Text tone="muted">{computer.name} is offline. This work waits there until it's back.</Text>
            </View>
          ) : waiting?.type === "approval" ? (
            <ApprovalPanel approval={waiting.approval} onAnswer={(said) => answer(id, waiting.approval.id, said)} />
          ) : (
            <MessageComposer
              value={draft}
              onChangeText={setDraft}
              prompt={state === "working" ? "Steer the agent" : "Reply"}
              onStop={state === "working" ? () => stop(id) : undefined}
              onSend={() => {
                send(id, draft.trim());
                setDraft("");
              }}
              items={
                <View className="flex-row items-center gap-2 px-1">
                  <Mark of={`engine:${engine}`} />
                  <Text size="meta" tone="muted">{engineNames[engine]}</Text>
                </View>
              }
            />
          )}
        </View>
      </KeyboardAvoidingView>
    </>
  );
}

const said: Record<Answer, string> = {
  once: "You allowed this once",
  thread: "You allowed this for the thread",
  always: "You always allow this",
  denied: "You denied this",
};

function Item({ item }: { item: TurnItem }) {
  switch (item.type) {
    case "user":
      return (
        <View className="ml-12 self-end rounded-xl bg-charcoal-hover px-3 py-2">
          <Text selectable size="body" tone="bright">{item.text}</Text>
        </View>
      );
    case "reply":
      return <Text selectable size="body">{item.text}</Text>;
    case "work":
      return <TurnFold summary={`Worked for ${item.duration}, ${item.steps.length} steps`} steps={item.steps} />;
    case "working":
      return (
        <View className="flex-row items-center gap-2">
          <StateMark state="working" />
          <Text tone="muted">{item.text}</Text>
        </View>
      );
    case "approval":
      return item.approval.answer ? (
        <View>
          <Text tone="muted">{said[item.approval.answer]}</Text>
          <Text mono size="caption" numberOfLines={2}>{item.approval.subject}</Text>
        </View>
      ) : null;
  }
}

/** Takes the composer's place until it is answered, so a request can't scroll out of sight. */
function ApprovalPanel({ approval, onAnswer }: { approval: Approval; onAnswer: (answer: Answer) => void }) {
  const [more, setMore] = useState(false);
  const choose = (answer: Answer) => {
    void Haptics.notificationAsync(
      answer === "denied" ? Haptics.NotificationFeedbackType.Warning : Haptics.NotificationFeedbackType.Success,
    );
    onAnswer(answer);
  };
  return (
    <>
      <QuestionPanel
        title={approval.question}
        line={approval.reason}
        actions={
          <>
            <IconButton label="More answers" icon={Ellipsis} variant="secondary" className="mr-auto min-h-10 min-w-10" onPress={() => setMore(true)} />
            <Button size="lg" variant="quiet" label="Deny" onPress={() => choose("denied")} />
            <Button size="lg" variant="primary" label="Allow once" onPress={() => choose("once")} />
          </>
        }
      >
        <ScrollView bounces={false} style={{ maxHeight: 160 }} className="rounded-lg bg-control-hover">
          <Text selectable mono size="meta" className="p-3">{approval.subject}</Text>
        </ScrollView>
      </QuestionPanel>
      <ActionSheet
        open={more}
        onClose={() => setMore(false)}
        label="More answers"
        rows={[
          { label: "Allow for this thread", onPress: () => choose("thread") },
          { label: "Always allow", onPress: () => choose("always") },
        ]}
      />
    </>
  );
}
