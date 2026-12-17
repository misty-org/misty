import { useContext, useEffect, useLayoutEffect, useState } from "react";
import { PanelsTopLeft } from "lucide-react";
import {
  IconButton,
  FloatingTerminalPanel,
  normalizeFloatingTerminalLayout,
  type FloatingTerminalLayout,
  normalizeFloatingTerminalToggleLayout,
  type FloatingTerminalToggleLayout,
} from "@misty/ui";
import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";
import { ModeTerminal, useModeTerminalTabs } from "@/features/agents";
import { setBrowserWebviewsSuspended, useSpaceWindowStore } from "@/features/app-windows";
import { useWindowSpace } from "@/features/spaces";
import { useShortcutHandler, useShortcutLabel } from "@/features/shortcuts";
import { useBottomBar } from "./bottom_bar_store";
import { showFloatingTerminal } from "./floating_terminal_open";
import { BottomBarModeContext } from "./bottom_bar_open_context";
import { navigationKey, useNavigationOwner } from "./shell_modes";

const layouts = createDeviceSettingMap<FloatingTerminalLayout>({
  scope: "shell.floating-terminal-layout.v1",
  normalize: normalizeFloatingTerminalLayout,
});
const toggles = createDeviceSettingMap<FloatingTerminalToggleLayout>({
  scope: "shell.floating-terminal-trigger.v1",
  normalize: normalizeFloatingTerminalToggleLayout,
});

/** Keep exactly one set of shortcuts alive, even without a status-bar trigger. */
export function HiddenFloatingTerminal({ statusVisible }: { statusVisible: boolean }) {
  const shown = useBottomBar(
    (state) => state.start.includes("floating") || state.end.includes("floating"),
  );
  return statusVisible && shown ? null : (
    <FloatingTerminalStatus keyboardOnly={!shown} barVisible={statusVisible} />
  );
}

export function FloatingTerminalStatus({
  keyboardOnly = false,
  barVisible = true,
}: { keyboardOnly?: boolean; barVisible?: boolean } = {}) {
  const navigation = useContext(BottomBarModeContext);
  const { account, profile, windowId } = useNavigationOwner();
  const id = useSpaceWindowStore((s) => s.identity.spaceId);
  const space = useWindowSpace();
  if (!navigation || navigation.mode === "terminal" || !account || (id && space?.id !== id))
    return null;
  const scope = navigationKey(account, profile, windowId, id);
  return (
    <TerminalPopover
      key={scope}
      scope={scope}
      keyboardOnly={keyboardOnly}
      barVisible={barVisible}
      onExpand={() => {
        navigation.terminalHandoff?.carry();
        navigation.switchMode("terminal");
      }}
    />
  );
}

function TerminalPopover({
  scope,
  onExpand,
  keyboardOnly,
  barVisible,
}: {
  scope: string;
  onExpand(): void;
  keyboardOnly: boolean;
  barVisible: boolean;
}) {
  const handoff = useContext(BottomBarModeContext)?.terminalHandoff;
  const [open, setOpen] = useState(() => handoff?.scope === scope && handoff.shouldOpen());
  useLayoutEffect(() => {
    handoff?.consumed();
  }, [handoff]);
  const layout = layouts.useEntry(scope);
  const toggle = toggles.useEntry(scope);
  const { tabs, surface, showShells, showHerdr } = useModeTerminalTabs(scope);
  const blocked = tabs.reduce((count, tab) => count + tab.waiting, 0);
  const shortcut = useShortcutLabel("workspace.floating_terminal");
  const maximizeShortcut = useShortcutLabel("workspace.maximize_floating_terminal");
  useEffect(
    () =>
      showFloatingTerminal.listen((target) => {
        if (scope === target) setOpen(true);
      }),
    [scope],
  );
  useShortcutHandler("workspace.floating_terminal", () => setOpen((previous) => !previous));
  useShortcutHandler("workspace.maximize_floating_terminal", () => {
    const maximized = !open || !layout?.maximized;
    layouts.set(scope, !maximized && !layout?.bounds ? undefined : { ...layout, maximized });
    setOpen(true);
  });
  useEffect(() => {
    if (!open) return;
    setBrowserWebviewsSuspended(true, "floating-terminal");
    return () => setBrowserWebviewsSuspended(false, "floating-terminal");
  }, [open]);
  const label = open ? "Hide floating terminal" : "Show floating terminal";
  return (
    <FloatingTerminalPanel
      open={open}
      onOpenChange={setOpen}
      workspace={{
        value: surface ?? "shells",
        onChange: (next) => (next === "herdr" ? showHerdr() : showShells()),
      }}
      layout={layout}
      toggle={{
        layout: toggle,
        barVisible,
        onLayoutChange: (next) => toggles.set(scope, next),
        onHide: () => {
          const { start, end, set } = useBottomBar.getState();
          set({
            start: start.filter((id) => id !== "floating"),
            end: end.filter((id) => id !== "floating"),
          });
        },
      }}
      maximizeShortcut={maximizeShortcut}
      onLayoutChange={(next) => layouts.set(scope, next)}
      onExpand={() => {
        if (!surface) showShells();
        onExpand();
      }}
      trigger={
        keyboardOnly || (!barVisible && !toggle?.floating) ? undefined : (
          <IconButton
            label={label}
            shortcut={shortcut}
            aria-pressed={open}
            count={open ? 0 : blocked}
            aria-label={blocked && !open ? `${label}, ${blocked} waiting` : label}
          >
            <PanelsTopLeft />
          </IconButton>
        )
      }
    >
      <ModeTerminal scope={scope} floating />
    </FloatingTerminalPanel>
  );
}
