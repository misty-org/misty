import type { QueuedMessage } from "@misty/agent-kit/host/queuedMessages";
import { ActionSheet, IconButton, Text } from "@misty-ui/mobile";
import {
  ArrowDown,
  ArrowUp,
  ArrowUpToLine,
  CornerDownRight,
  Ellipsis,
  Monitor,
  Pencil,
  X,
} from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { Asked } from "./Turn";

/** A message its computer hasn't taken yet, and what can still be done with it. */
export function WaitingMessage({
  message,
  computer,
  working,
  onSendNow,
  onChooseDevice,
  onMove,
  onEdit,
  onCancel,
}: {
  message: QueuedMessage;
  computer: string;
  /** The agent is busy, so that is what the message waits for. */
  working: boolean;
  /** Interrupts the busy Bot/agent with this waiting message now ("Tell it now"). */
  onSendNow?: () => void;
  /** Withdraws this message from its old device and re-signs it for another reachable computer. */
  onChooseDevice?: () => void;
  /** Moves it in front of all of them, or past the message before or after it. Each is left out when it changes nothing. */
  onMove: { front?: () => void; up?: () => void; down?: () => void };
  onEdit: () => void;
  onCancel: () => void;
}) {
  const [open, setOpen] = useState(false);
  const refused = message.state === "refused";
  const why = refused
    ? (message.refusal ?? `${computer} didn’t take this.`)
    : `Waiting for ${working ? "the agent to finish" : computer}`;
  return (
    <View className="gap-1">
      <View className="opacity-70">
        <Asked text={message.text} files={message.attachments} />
      </View>
      <View className="flex-row items-center justify-end gap-1">
        <Text size="caption" tone={refused ? "danger" : "muted"} className="shrink">
          {why}
        </Text>
        {message.state === "taken" ? null : (
          <IconButton label="Message options" icon={Ellipsis} onPress={() => setOpen(true)} />
        )}
      </View>
      <ActionSheet
        open={open}
        onClose={() => setOpen(false)}
        label="Message options"
        rows={[
          ...(onSendNow
            ? [{ label: "Tell it now", icon: CornerDownRight, onPress: onSendNow }]
            : []),
          ...(onChooseDevice
            ? [{ label: "Choose another device", icon: Monitor, onPress: onChooseDevice }]
            : []),
          { label: "Edit", icon: Pencil, onPress: onEdit },
          ...(onMove.front
            ? [{ label: "Move to front", icon: ArrowUpToLine, onPress: onMove.front }]
            : []),
          ...(onMove.up ? [{ label: "Move up", icon: ArrowUp, onPress: onMove.up }] : []),
          ...(onMove.down ? [{ label: "Move down", icon: ArrowDown, onPress: onMove.down }] : []),
          { label: "Remove message", icon: X, danger: true, onPress: onCancel },
        ]}
      />
    </View>
  );
}
