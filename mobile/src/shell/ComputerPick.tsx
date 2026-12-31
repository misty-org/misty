import { ActionSheet } from "@misty-ui/mobile";
import { useState } from "react";
import { useStore } from "@/model/store";

/** Which computer a page is about: the one asked for, or one that is awake. Its name in the page's bar changes it. */
export function useComputerPick(asked?: string) {
  const computers = useStore((state) => state.computers);
  const [picked, setPicked] = useState(asked);
  const [choosing, setChoosing] = useState(false);
  const computer =
    computers.find((item) => item.id === picked) ??
    computers.find((item) => item.online) ??
    computers[0];
  return {
    computer,
    line: computer && `${computer.name}${computer.online ? "" : ", offline"}`,
    choose: () => setChoosing(true),
    sheet: (onPick?: () => void) => (
      <ActionSheet
        open={choosing}
        onClose={() => setChoosing(false)}
        label="Computer"
        rows={computers.map((item) => ({
          label: item.name,
          detail: item.online ? undefined : "Offline",
          selected: item.id === computer?.id,
          onPress: () => {
            setPicked(item.id);
            onPick?.();
          },
        }))}
      />
    ),
  };
}
