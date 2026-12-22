import { ChangeCount, Mark, Press, StateMark, Text, type RowActions } from "@misty/ui-native";
import { View } from "react-native";
import { usePlace } from "@/model/store";
import type { Conversation } from "@/model/types";

export function ConversationRow({
  conversation,
  onPress,
  ...rowActions
}: { conversation: Conversation; onPress: () => void } & RowActions) {
  const { workspace, computer } = usePlace(conversation.workspaceId);
  const { state } = conversation;
  return (
    <Press {...rowActions} scrolls wash="bg-row-active" className="flex-row gap-3 bg-charcoal-bg px-4 py-2.5" onPress={onPress}>
      <View className="pt-0.5">
        <Mark of={`engine:${conversation.engine}`} size={21} />
      </View>
      <View className="min-w-0 flex-1 gap-px">
        <View className="flex-row items-center gap-2">
          <Text oneLine tone="bright" weight="medium" className="min-w-0 flex-1">{conversation.title}</Text>
          <Text size="meta" tone="muted" className="tabular-nums">{conversation.when}</Text>
        </View>
        <View className="flex-row items-center gap-2">
          <Text oneLine size="meta" tone={state === "waiting" || state === "failed" ? state : "default"} className="min-w-0 flex-1">
            {conversation.preview}
          </Text>
          {state === "idle" ? null : <StateMark state={state} />}
        </View>
        <View className="flex-row items-center gap-2">
          <Text oneLine size="caption" tone="muted" className="min-w-0 shrink">
            {[workspace?.name, computer?.name].filter(Boolean).join(" · ")}
          </Text>
          {conversation.added ? <ChangeCount added={conversation.added} removed={conversation.removed ?? 0} /> : null}
        </View>
      </View>
    </Press>
  );
}
