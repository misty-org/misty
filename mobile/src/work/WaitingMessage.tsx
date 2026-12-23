import type { QueuedMessage } from "@misty/work/host/queued_messages";
import { ActionSheet, IconButton, Text } from "@misty/ui-native";
import { ArrowDown, ArrowUp, CornerDownRight, Ellipsis, Pencil, X } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { Asked } from "./Turn";

/** A message its computer hasn't taken yet, and what can still be done with it. */
export function WaitingMessage({
  message,
  computer,
  working,
  onSendNow,
  onMove,
  onEdit,
  onCancel,
}: {
  message: QueuedMessage;
  computer: string;
  /** The agent is busy, so that is what the message waits for. */
  working: boolean;
  /** Given while the agent can be told in the middle of its work. */
  onSendNow?: () => void;
  /** Moves it past the message before or after it. Each is left out at that end. */
  onMove: { up?: () => void; down?: () => void };
  onEdit: () => void;
  onCancel: () => void;
}) {
  const [open, setOpen] = useState(false);
  const refused = message.state === "refused";
  const why = refused ? (message.refusal ?? `${computer} didn’t take this.`) : `Waiting for ${working ? "the agent to finish" : computer}`;
  return (
    <View className="gap-1">
      <View className="opacity-70"><Asked text={message.text} files={message.attachments} /></View>
      <View className="flex-row items-center justify-end gap-1">
        <Text size="caption" tone={refused ? "danger" : "muted"} className="shrink">{why}</Text>
        {message.state === "taken" ? null : <IconButton label="Message options" icon={Ellipsis} onPress={() => setOpen(true)} />}
      </View>
      <ActionSheet
        open={open}
        onClose={() => setOpen(false)}
        label="Message options"
        rows={[
          ...(onSendNow ? [{ label: "Send now", icon: CornerDownRight, onPress: onSendNow }] : []),
          { label: "Edit", icon: Pencil, onPress: onEdit },
          ...(onMove.up ? [{ label: "Move up", icon: ArrowUp, onPress: onMove.up }] : []),
          ...(onMove.down ? [{ label: "Move down", icon: ArrowDown, onPress: onMove.down }] : []),
          { label: "Remove message", icon: X, danger: true, onPress: onCancel },
        ]}
      />
    </View>
  );
}
