import { ActionSheet, IconButton, Text } from "@misty-ui/mobile";
import { Ellipsis, Pencil, RotateCw, Trash2 } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { filesOfUnsent, textOfUnsent, type Unsent } from "@/model/unsentStore";
import { Asked } from "./Turn";

/** A message that is still only on this phone. It goes out by itself, unless something changed that the person has to know. */
export function UnsentMessage({
  item,
  onAgain,
  onEdit,
  onDelete,
}: {
  item: Unsent;
  onAgain: () => void;
  onEdit?: () => void;
  onDelete: () => void;
}) {
  const [open, setOpen] = useState(false);
  return (
    <View className="gap-1">
      <View className="opacity-70">
        <Asked text={textOfUnsent(item)} files={filesOfUnsent(item)} />
      </View>
      <View className="flex-row items-center justify-end gap-1">
        <Text size="caption" tone={item.problem ? "danger" : "muted"} className="shrink">
          {item.problem ?? "Not sent yet"}
        </Text>
        <IconButton label="Message options" icon={Ellipsis} onPress={() => setOpen(true)} />
      </View>
      <ActionSheet
        open={open}
        onClose={() => setOpen(false)}
        label="Message options"
        rows={[
          { label: item.problem ? "Send again" : "Try now", icon: RotateCw, onPress: onAgain },
          ...(onEdit ? [{ label: "Edit", icon: Pencil, onPress: onEdit }] : []),
          { label: "Delete", icon: Trash2, danger: true, onPress: onDelete },
        ]}
      />
    </View>
  );
}
