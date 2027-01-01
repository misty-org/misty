import type { BuildArea } from "@misty/agent-kit/build/buildRequests";
import { EmptyState, PageHeader, SectionHeading } from "@misty-ui/mobile";
import type { ReactNode } from "react";
import { ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useBuild } from "@/state/buildFollow";
import { usePlace, useStore } from "@/state/store";
import type { Computer, Conversation } from "@/state/types";
import { AskedPage } from "@/features/build/repository/AskedPage";

/** The chat a page is about, with the computer that knows the rest. */
export function BuildPage({
  id,
  title,
  onBack,
  children,
}: {
  id: string;
  title: string;
  onBack: () => void;
  children: (conversation: Conversation) => ReactNode;
}) {
  const conversation = useStore((state) => state.conversations.find((item) => item.id === id));
  if (conversation) return children(conversation);
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader title={title} onBack={onBack} />
      <EmptyState title="This conversation was archived" />
    </View>
  );
}

/** Asks a chat's computer about one part of what Build does for the chat. */
export function useChatBuild<Answer>(
  conversation: Conversation,
  area: BuildArea,
  what: string,
  ask: (computerId: string) => Promise<Answer>,
) {
  const { computer } = usePlace(conversation);
  return { computer, asked: useBuild(computer, area, what, ask, conversation.id) };
}

/** A page of rows a chat's computer answers for. */
export function BuildList<Answer>({
  conversation,
  title,
  label,
  computer,
  asked,
  problem,
  actions,
  onBack,
  children,
}: {
  conversation: Conversation;
  title: string;
  label: string;
  computer?: Computer;
  asked: { answer?: Answer; problem?: string; loading: boolean; reload: () => void };
  problem?: string;
  actions?: ReactNode;
  onBack: () => void;
  children: (answer: Answer) => ReactNode;
}) {
  const { bottom } = useSafeAreaInsets();
  return (
    <AskedPage
      title={title}
      line={conversation.title}
      onBack={onBack}
      label={label}
      computer={computer}
      nowhere="Its computer was removed"
      asked={asked}
      problem={problem}
      actions={actions}
    >
      {(answer) => (
        <ScrollView
          className="flex-1"
          contentContainerClassName="w-full max-w-3xl self-center gap-4 pt-2"
          contentContainerStyle={{ paddingBottom: bottom + 18, flexGrow: 1 }}
        >
          {children(answer)}
        </ScrollView>
      )}
    </AskedPage>
  );
}

export const Part = ({
  title,
  count,
  children,
}: {
  title: string;
  count?: number;
  children: ReactNode;
}) => (
  <View className="gap-1">
    <SectionHeading title={title} count={count} />
    {children}
  </View>
);
