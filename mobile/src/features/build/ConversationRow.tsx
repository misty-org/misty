import {
  AgentLogo,
  ChangeCount,
  Press,
  StateMark,
  Text,
  useLargeText,
  type RowActions,
} from "@misty-ui/mobile";
import { View } from "react-native";
import { shortTime } from "@/features/spaces/chats/time";
import { usePlace } from "@/state/store";
import { lineOf, stateOf } from "@/state/turnReading";
import type { Conversation } from "@/state/types";

export function ConversationRow({
  conversation,
  active,
  onPress,
  ...rowActions
}: {
  conversation: Conversation;
  /** It is open beside the list. */ active?: boolean;
  onPress: () => void;
} & RowActions) {
  const { workspace, computer } = usePlace(conversation);
  const state = stateOf(conversation);
  const line = lineOf(conversation, computer?.name);
  const large = useLargeText();
  const at = (
    <Text size="meta" tone="muted" className="tabular-nums">
      {shortTime(Date.parse(conversation.updated_at))}
    </Text>
  );
  return (
    <Press
      {...rowActions}
      scrolls
      active={active}
      wash="bg-row-active"
      className="flex-row gap-3 bg-charcoal-bg px-4 py-2.5"
      onPress={onPress}
    >
      <View className="pt-0.5">
        <AgentLogo agent={conversation.engine_id} size={21} />
      </View>
      <View className="min-w-0 flex-1 gap-px">
        <View className="flex-row items-center gap-2">
          <Text oneLine={!large} tone="bright" weight="medium" className="min-w-0 flex-1">
            {conversation.title}
          </Text>
          {large ? null : at}
        </View>
        {line || state !== "idle" ? (
          <View className="flex-row items-center gap-2">
            <Text
              oneLine={!large}
              size="meta"
              tone={state === "waiting" || state === "failed" ? state : "default"}
              className="min-w-0 flex-1"
            >
              {line}
            </Text>
            {state === "idle" ? null : <StateMark state={state} />}
          </View>
        ) : null}
        <View className="flex-row items-center gap-2">
          <Text oneLine size="caption" tone="muted" className="min-w-0 shrink">
            {[workspace?.name, computer?.name].filter(Boolean).join(" · ")}
          </Text>
          {conversation.added ? (
            <ChangeCount added={conversation.added} removed={conversation.removed ?? 0} />
          ) : null}
        </View>
        {large ? at : null}
      </View>
    </Press>
  );
}
