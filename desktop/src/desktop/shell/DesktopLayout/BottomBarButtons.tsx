import { Keyboard, Moon, Search, Sun, ZoomIn } from "lucide-react";
import { useWindowDockingLayout } from "@/features/app-windows";
import { useSidebarCollapsedStore } from "@/shell";
import { openSettings, useAppThemeStore, useSettingsStore } from "@/features/settings";
import { appZoomDefault, setAppZoom, useAppZoomValue } from "@/shared/hooks/use_app_zoom";
import { Button, IconButton, SidebarToggle, Tooltip } from "@misty/ui";
import { useSearchDialog } from "./search/search_store";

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

export function SearchButton() {
  return (
    <IconButton label="Search" onClick={() => useSearchDialog.getState().setOpen(true)}>
      <Search />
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
