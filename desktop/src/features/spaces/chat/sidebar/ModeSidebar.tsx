import { Hash, MessageSquare } from "lucide-react";
import type { ReactNode } from "react";
import { ChoiceGroup, FramedBar, OverflowFadeText, Separator, Text } from "@misty-ui/desktop";
import { useSpacesStore } from "@/features/spaces";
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
      label="Social view"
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
  spaceId,
  trailing,
}: {
  spaceId: string | null;
  trailing?: ReactNode;
}) {
  const space = useSpacesStore((s) =>
    spaceId ? s.spaces.find((item) => item.id === spaceId) : undefined,
  );
  const bar = (
    <FramedBar
      aria-label="Current Space"
      size="main"
      className="px-2"
      data-misty-window-drag-block="true"
      start={
        space?.name ? (
          <Text as="h1" weight="semibold" size="control" className="min-w-0 pl-(--ui-icon-inset)">
            <OverflowFadeText>{space.name}</OverflowFadeText>
          </Text>
        ) : undefined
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
