import { Hash, MessageSquare } from "lucide-react";
import type { ReactNode } from "react";
import { ChoiceGroup, FramedBar, Separator, Text } from "@misty/ui";
import { useSpacesStore, useWindowSpace } from "@/features/spaces";
export type ChatsViewMode = "channels" | "dms";

export function ChatsViewToggle({
  value,
  onChange,
}: {
  value: ChatsViewMode;
  onChange(next: ChatsViewMode): void;
}) {
  return (
    <ChoiceGroup<ChatsViewMode>
      label="Chats view"
      value={value}
      onChange={onChange}
      track="well"
      options={[
        { value: "channels", label: "Channels", icon: Hash, iconOnly: true },
        { value: "dms", label: "Direct Messages", icon: MessageSquare, iconOnly: true },
      ]}
    />
  );
}

export function ModeSidebarHeader({
  spaceSwitcher,
  spaceId,
  trailing,
}: {
  spaceSwitcher?: ReactNode;
  spaceId?: string | null;
  trailing?: ReactNode;
}) {
  const windowSpace = useWindowSpace();
  const chosenSpace = useSpacesStore((s) =>
    spaceId ? s.spaces.find((item) => item.id === spaceId) : undefined,
  );
  const space = spaceId !== undefined ? chosenSpace : windowSpace;
  const bar = (
    <FramedBar
      aria-label="Current Space"
      size="main"
      className="px-2"
      data-misty-window-drag-block="true"
      start={
        spaceSwitcher ?? (
          <Text weight="semibold" size="control" className="pl-(--ui-icon-inset)">
            {space?.name ?? "Spaces"}
          </Text>
        )
      }
    >
      {trailing}
    </FramedBar>
  );
  return (
    <>
      {bar}
      <Separator />
    </>
  );
}
