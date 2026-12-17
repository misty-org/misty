import { SquareTerminal } from "lucide-react";
import type { ReactNode } from "react";
import { FramedBar, NavGroupHeading, Separator, Text } from "@misty/ui";
import { useModeTerminalTabs } from "@/features/agents";
import {
  activeLayoutView,
  useSpaceWindowStore,
  useWorkspaceStore,
  type WorkspaceView,
} from "@/features/app-windows";
import { SpaceSelector, useWindowSpace } from "@/features/spaces";
import { SidebarRow } from "./SidebarRow";
import { localPagePath, navigationKey, useNavigationOwner } from "./shell_modes";
import { revealDestination } from "./use_shell_navigation";

type Props = { onOpen(view: WorkspaceView): void };

export function ModeSidebarHeader({
  spaceSwitcher,
  workbench,
}: {
  spaceSwitcher?: ReactNode;
  workbench: boolean;
}) {
  const space = useWindowSpace();
  const bar = (
    <FramedBar
      aria-label="Current Space"
      size={workbench ? "tools" : "main"}
      className={workbench ? undefined : "px-2"}
      data-misty-window-drag-block="true"
      start={
        spaceSwitcher ?? (
          <Text weight="semibold" size="control" className="pl-(--ui-control-inset)">
            {workbench ? "Work" : !space || space.is_personal ? "Personal" : space.name}
          </Text>
        )
      }
    >
      {!workbench && space && !space.is_personal && <SpaceSelector space={space} compact />}
    </FramedBar>
  );
  if (workbench) return bar;
  return (
    <>
      {bar}
      <Separator />
    </>
  );
}

export { WorkbenchViews } from "./workbench/WorkbenchViews";

export function TerminalSessions({ onOpen }: Props) {
  const { account, profile, windowId } = useNavigationOwner();
  const id = useSpaceWindowStore((s) => s.identity.spaceId);
  const { tabs, activeId, select } = useModeTerminalTabs(
    navigationKey(account, profile, windowId, id),
  );
  const route = localPagePath(id, "terminal");
  const current = useWorkspaceStore((s) => activeLayoutView(s.layout)?.route === route);
  return (
    <nav
      aria-label="Terminal sessions"
      className="flex min-h-0 flex-1 flex-col gap-1 overflow-y-auto px-2 pt-1 pb-4"
    >
      <NavGroupHeading name="This computer" />
      {tabs.map((tab) => (
        <SidebarRow
          key={tab.id}
          icon={<SquareTerminal />}
          current={current && tab.id === activeId}
          label={tab.title}
          onOpen={() => {
            select(tab.id);
            revealDestination(route, onOpen);
          }}
        />
      ))}
      {!tabs.length && (
        <SidebarRow
          icon={<SquareTerminal />}
          label="Local terminal"
          current={current}
          onOpen={() => revealDestination(route, onOpen)}
        />
      )}
    </nav>
  );
}
