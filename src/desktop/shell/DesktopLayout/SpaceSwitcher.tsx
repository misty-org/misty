import type { ComponentProps } from "react";
import { useSpaceWindowStore } from "@/features/app-windows";
import { spaceArtifactsPath, spaceChatPath } from "@/features/spaces";
import { shellOpenRoute, shellSwitchSpace } from "@/shell/shell_navigation_port";
import { SpaceSwitcher as Picker } from "@/features/spaces/chat/sidebar/SpaceSwitcher";
export { useSpaceSwitcher } from "@/features/spaces/chat/sidebar/SpaceSwitcher";
import { useAttentionCounts } from "./attention";
import { lastSocialSection, socialSectionKey, useNavigationOwner } from "./shell_modes";

export function SpaceSwitcher({
  value,
  onSelect,
  ...props
}: Omit<ComponentProps<typeof Picker>, "counts" | "onSelect"> & {
  onSelect?: (id: string | null) => void;
}) {
  const { account, profile } = useNavigationOwner();
  const id = useSpaceWindowStore((s) => s.identity.spaceId);
  const counts = useAttentionCounts();
  return (
    <Picker
      {...props}
      counts={counts}
      value={onSelect ? value : id}
      onSelect={
        onSelect ??
        ((next) => {
          if (!next) return;
          if (next !== id) shellSwitchSpace(next);
          const section = lastSocialSection.get(socialSectionKey(account, profile, next));
          shellOpenRoute(section === "library" ? spaceArtifactsPath(next) : spaceChatPath(next));
        })
      }
    />
  );
}
