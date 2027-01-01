import type { QueuedMessage } from "@misty/agent-kit/host/queuedMessages";
import { Button, IconButton, Text } from "@misty-ui/mobile";
import { X } from "lucide-react-native";
import { ScrollView, View } from "react-native";

/** What was said to a Bot while it works. It reads each when it is done, unless it is told now. */
export function NextMessages({
  messages,
  working,
  busy,
  onTell,
  onRemove,
}: {
  messages: readonly QueuedMessage[];
  working: boolean;
  /** The one something is being done with. */ busy?: string;
  onTell: (message: QueuedMessage) => void;
  onRemove: (message: QueuedMessage) => void;
}) {
  const shown = messages.filter((message) => message.state !== "taken");
  if (!shown.length) return null;
  return (
    <ScrollView
      nestedScrollEnabled
      keyboardShouldPersistTaps="handled"
      className="mx-3 max-h-40 grow-0 rounded-xl bg-row-hover"
      contentContainerClassName="py-1"
    >
      {shown.map((message) => {
        const refused = message.state === "refused";
        const files = message.attachments.map((file) => file.name).join(", ");
        return (
          <View key={message.id} className="min-h-11 flex-row items-center gap-2 pr-1 pl-3">
            <View className="min-w-0 flex-1">
              <Text oneLine size="meta">
                {message.text || files}
              </Text>
              <Text oneLine={!refused} size="caption" tone={refused ? "danger" : "muted"}>
                {refused ? (message.refusal ?? "This wasn’t taken.") : "Next"}
              </Text>
            </View>
            {working && !refused ? (
              <Button
                size="sm"
                label="Tell it now"
                busy={busy === message.id}
                disabled={Boolean(busy)}
                onPress={() => onTell(message)}
              />
            ) : null}
            <IconButton
              label="Take back"
              icon={X}
              disabled={Boolean(busy)}
              onPress={() => onRemove(message)}
            />
          </View>
        );
      })}
    </ScrollView>
  );
}
