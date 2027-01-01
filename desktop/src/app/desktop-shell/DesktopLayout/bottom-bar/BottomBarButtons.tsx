import { useContext } from "react";
import { BotMessageSquare, Keyboard, Moon, Sun, ZoomIn } from "lucide-react";
import { buddyActivity, useBuddyName, useBuddyState } from "@features/agents/buddy/buddyState";
import { useWindowDockingLayout } from "@app/windows";
import { AgentRulesButton } from "@features/spaces/permissions";
import { useWindowSpace } from "@features/spaces";
import { useSidebarCollapsedStore } from "@app/shell";
import { openSettings, useAppThemeStore, useSettingsStore } from "@features/settings";
import { appZoomDefault, setAppZoom, useAppZoomValue } from "@shared/hooks/useAppZoom";
import { Button, IconButton, IndicatorDot, SidebarToggle, Tooltip } from "@misty-ui/desktop";
import type { RulePage } from "@misty/live/permissions/pageRules";
import { BottomBarModeContext } from "@app/shell/bottomBarOpenContext";
import { useBuddyPanel } from "@features/agents/page-agents/buddyPanelStore";
import type { RailSection } from "@app/shell/pageDestinations";

const rulePageBySection: Partial<Record<RailSection, RulePage>> = {
  work: "my_work",
  bots: "bots",
  automations: "bots",
  tasks: "tasks",
  chats: "social",
  library: "library",
  calendar: "calendar",
  hub: "hub",
};

export function AgentPermissionsButton() {
  const nav = useContext(BottomBarModeContext);
  const space = useWindowSpace();
  const page = (nav?.section ? rulePageBySection[nav.section] : undefined) ?? "my_work";
  return <AgentRulesButton page={page} space={space} />;
}

export function BuddyPanelButton({ placement = "bar" }: { placement?: "bar" | "bottom" } = {}) {
  const open = useBuddyPanel((state) => state.open);
  const toggle = useBuddyPanel((state) => state.toggle);
  const { state, permissions } = useBuddyState();
  const buddyName = useBuddyName();
  const { active, needsSetup } = buddyActivity(state, permissions);
  const topBar = placement === "bar";
  return (
    <span className="relative flex">
      <IconButton
        label={needsSetup ? `${buddyName} (setup needed)` : buddyName}
        tooltipSide={topBar ? "bottom" : "top"}
        aria-pressed={open}
        data-misty-window-drag-block={topBar ? "true" : undefined}
        onClick={toggle}
      >
        <BotMessageSquare />
      </IconButton>
      {/* The bar's ends clip whatever hangs over them, so the dot stays inside the button. */}
      {active || needsSetup ? (
        <IndicatorDot state={active ? "working" : "waiting"} className="top-0.5 right-0.5" />
      ) : null}
    </span>
  );
}

export function ZoomLevel() {
  const zoom = useAppZoomValue();
  if (zoom === appZoomDefault) return null;
  return (
    <Tooltip content="Reset to 100%">
      <Button variant="quiet" icon={ZoomIn} onClick={() => setAppZoom(appZoomDefault)}>
        {`${Math.round(zoom * 100)}%`}
      </Button>
    </Tooltip>
  );
}

export function ShortcutsButton() {
  return (
    <IconButton label="Shortcuts" onClick={() => openSettings("shortcuts")}>
      <Keyboard />
    </IconButton>
  );
}

export function SidebarButton({ side }: { side?: "left" | "right" }) {
  const docking = useWindowDockingLayout();
  const collapsed = useSidebarCollapsedStore((state) => state.collapsed);
  return (
    <SidebarToggle
      side={side ?? docking.tabs}
      collapsed={collapsed}
      onToggle={() => useSidebarCollapsedStore.getState().toggle()}
    />
  );
}

export function ThemeButton() {
  const dark = useAppThemeStore((state) => state.resolvedTheme) === "dark";
  return (
    <IconButton
      label={dark ? "Switch to the light theme" : "Switch to the dark theme"}
      onClick={() =>
        useSettingsStore
          .getState()
          .updateSetting("appearance", "theme_mode", dark ? "light" : "dark")
      }
    >
      {dark ? <Sun /> : <Moon />}
    </IconButton>
  );
}
