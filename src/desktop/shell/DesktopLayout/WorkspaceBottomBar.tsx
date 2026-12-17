import { useEffect, useContext } from "react";
import { useShallow } from "zustand/react/shallow";
import type { WorkspaceView } from "@/features/app-windows";
import { AgentDashboardHost } from "./AgentDashboardHost";
import { PluginStatusStart, PluginStatusEnd } from "./PluginStatus";
import { UsageVisibilityOptions } from "./StatusUsage";
import { RotateCcw } from "lucide-react";
import { BottomBarModeContext } from "./bottom_bar_open_context";
import {
  MenuCheckItem,
  MenuSeparator,
  MenuSubmenu,
  MenuItem,
  StatusBarSurface,
  CustomizableBar,
  type BarItem,
  type BarLayout,
} from "@misty/ui";
import { BottomBarOpenContext, bottomBarItems } from "./BottomBarItems";
import {
  bottomBarDefaults,
  bottomBarItemIds,
  useBottomBar,
  type BottomBarItemId,
} from "./bottom_bar_store";

type Side = "start" | "end";

const items = Object.fromEntries(
  bottomBarItemIds.map((id) => {
    const { label, Item } = bottomBarItems[id];
    return [id, { label, node: <Item /> }];
  }),
) as Record<BottomBarItemId, BarItem>;

const technical: BottomBarItemId[] = [
  "usage",
  "awake",
  "blame",
  "resources",
  "ports",
  "machines",
  "terminal",
  "floating",
  "attention",
];
const pinned = new Set<BottomBarItemId>(["usage", "attention"]);

const homeSide = (id: BottomBarItemId): Side =>
  bottomBarDefaults.start.includes(id) ? "start" : "end";

export function WorkspaceBottomBar(props: {
  gridColumn: number | string;
  onOpen(view: WorkspaceView): void;
}) {
  const { start, end } = useBottomBar(
    useShallow((state) => ({ start: state.start, end: state.end })),
  );
  useEffect(() => void useBottomBar.getState().load(), []);
  const mode = useContext(BottomBarModeContext)?.mode;
  const eligible = (id: BottomBarItemId) => {
    if (!technical.includes(id)) return true;
    if (!mode) return false;
    if (id === "blame") return mode === "workbench";
    return mode !== "terminal" || id !== "floating";
  };
  const visible = (id: BottomBarItemId) => start.includes(id) || end.includes(id);
  const toggle = (id: BottomBarItemId, enabled: boolean) => {
    const next = { start: start.filter((i) => i !== id), end: end.filter((i) => i !== id) };
    if (enabled) next[homeSide(id)].push(id);
    useBottomBar.getState().set(next);
  };
  const control = (id: BottomBarItemId) => (
    <MenuCheckItem
      key={id}
      label={items[id].label}
      checked={visible(id)}
      onCheckedChange={(on) => toggle(id, on)}
    />
  );
  const technicalOptions = technical.filter(eligible);
  const windowOptions = bottomBarItemIds.filter((id) => !technical.includes(id)).map(control);
  const menu = (
    <>
      {technicalOptions.length ? (
        <>
          {control("usage")}
          {visible("usage") && <UsageVisibilityOptions />}
          <MenuSeparator />
          {technicalOptions.filter((id) => id !== "usage").map(control)}
          <MenuSeparator />
          <MenuSubmenu label="Window controls">{windowOptions}</MenuSubmenu>
        </>
      ) : (
        windowOptions
      )}
      <MenuSeparator />
      <MenuItem
        icon={RotateCcw}
        label="Reset to default"
        onSelect={() => useBottomBar.getState().reset()}
      />
    </>
  );
  const layoutOf = (side: Side): BarLayout => {
    const shown = side === "start" ? start : end;
    // Keep the positions of hidden mode-specific controls while reordering items.
    return { order: shown, hidden: shown.filter((id) => pinned.has(id) || !eligible(id)) };
  };
  const save = (side: Side, next: BarLayout) => {
    const shown = next.order as BottomBarItemId[];
    useBottomBar.getState().set(side === "start" ? { start: shown, end } : { start, end: shown });
  };
  const bar = (side: Side) => (
    <CustomizableBar
      label={side === "start" ? "Window bar start" : "Window bar end"}
      axis="x"
      contextMenu={false}
      items={items}
      layout={layoutOf(side)}
      onChange={(next) => save(side, next)}
      onReset={() => useBottomBar.getState().reset()}
      className={
        side === "start" ? "min-w-0 flex-1 self-stretch" : "min-w-0 justify-end self-stretch"
      }
    />
  );
  return (
    <BottomBarOpenContext.Provider value={props.onOpen}>
      <AgentDashboardHost>
        <StatusBarSurface
          aria-label="Window bar"
          style={{ gridColumn: props.gridColumn, gridRow: 4 }}
          menu={menu}
          usage={
            eligible("usage") &&
            visible("usage") && (
              <>
                <PluginStatusStart />
                {items.usage.node}
              </>
            )
          }
          attention={eligible("attention") && visible("attention") && items.attention.node}
          start={
            <>
              {eligible("usage") && !visible("usage") && <PluginStatusStart />}
              {bar("start")}
            </>
          }
          end={
            <>
              {eligible("usage") && <PluginStatusEnd />}
              {bar("end")}
            </>
          }
        />
      </AgentDashboardHost>
    </BottomBarOpenContext.Provider>
  );
}
