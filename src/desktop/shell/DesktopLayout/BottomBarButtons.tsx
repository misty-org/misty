import { Keyboard, Moon, PanelRight, Plus, Search, Sun, ZoomIn } from "lucide-react";
import { useWindowDockingLayout } from "@/features/app-windows";
import { useSidebarCollapsedStore } from "@/shell";
import { useMistyPanelStore } from "@/features/agents";
import { openSettings, useAppThemeStore, useSettingsStore } from "@/features/settings";
import { appZoomDefault, setAppZoom, useAppZoomValue } from "@/shared/hooks/use_app_zoom";
import { Button, IconButton, SidebarToggle, Tooltip } from "@misty/ui";
import { useBottomBarOpen as useOpen } from "./bottom_bar_open_context";
import { useSearchDialog } from "./search/search_store";
import { openNewTab } from "./space_navigation";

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

export function NewTabButton() {
  const open = useOpen();
  return (
    <IconButton label="New tab" onClick={() => openNewTab(open)}>
      <Plus />
    </IconButton>
  );
}

export function SearchButton() {
  return (
    <IconButton label="Search" onClick={() => useSearchDialog.getState().setOpen(true)}>
      <Search />
    </IconButton>
  );
}

export function MistyPanelButton() {
  const open = useMistyPanelStore((state) => state.chatOpen);
  return (
    <IconButton
      label={open ? "Hide the Misty panel" : "Show the Misty panel"}
      aria-pressed={open}
      onClick={() => useMistyPanelStore.getState().toggle()}
    >
      <PanelRight />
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
