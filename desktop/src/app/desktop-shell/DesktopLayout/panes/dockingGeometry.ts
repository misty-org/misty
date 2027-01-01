import type { CSSProperties } from "react";
import type { DockingLayout } from "@app/shell/dockingLayout";
import { remCss } from "@misty-ui/desktop";

export const dockingMetrics = {
  titlebar: 38,
  sideTabInset: 0,
  sideTabs: 280,
  gap: 6,
  // Matches the left rail's outer padding: (--app-rail-size 52px - --ui-control-size 30px) / 2.
  sideGap: 11,
  tab: 28,
  edge: 6,
  spaceBar: 36,
  paneRadius: 13,
};
export const dockingMotion = { duration: 150, easing: "cubic-bezier(0.16, 1, 0.3, 1)" };
type ShellStyle = CSSProperties & Record<`--${string}`, string | number>;

export function dockingGeometry({
  navigation,
  sideTabsWidth = dockingMetrics.sideTabs,
}: DockingLayout & {
  sideTabsWidth?: number;
}) {
  const { titlebar, gap, sideGap, edge, paneRadius } = dockingMetrics;
  const frame: ShellStyle = {
    gridTemplateColumns: "0px minmax(0, 1fr) 0px",
    gridTemplateRows: `${remCss(titlebar)} 0px minmax(0, 1fr) 0px`,
    "--shell-titlebar": remCss(titlebar),
    "--shell-side-tabs": remCss(sideTabsWidth),
    "--shell-side-tab-inset": remCss(dockingMetrics.sideTabInset),
    "--shell-tab-height": remCss(dockingMetrics.tab),
    "--shell-gap": remCss(gap),
    "--shell-edge": remCss(edge),
    "--shell-motion-duration": `${dockingMotion.duration}ms`,
    "--shell-motion-easing": dockingMotion.easing,
  };
  const seams = {
    top: gap,
    bottom: 0,
    left: sideGap,
    right: sideGap,
  };
  frame["--pane-frame"] = remCss(edge);
  frame["--pane-seam-color"] = "transparent";
  frame["--pane-radius"] = remCss(paneRadius);
  frame["--pane-edge"] = "var(--color-charcoal-border)";
  for (const side of ["top", "right", "bottom", "left"] as const)
    frame[`--pane-seam-${side}`] = remCss(seams[side]);
  for (const y of ["top", "bottom"] as const)
    for (const x of ["left", "right"] as const)
      frame[`--pane-corner-${y}-${x}`] = remCss(
        seams[y] && seams[x] ? Math.max(seams[y], seams[x]) + paneRadius : 0,
      );
  const content: CSSProperties = { gridColumn: 2, gridRow: "1 / 4" };
  const railFlush = navigation === "right";
  return { frame, content, railFlush };
}

/** Match the actual toolbar even when the window or the UI grid is scaled. */
export function windowToolbarCenter(shell: HTMLElement | null): number | null {
  const button = shell?.querySelector<HTMLElement>(".misty-sidebar-head button");
  if (!shell || !button) return null;
  const frame = shell.getBoundingClientRect();
  const control = button.getBoundingClientRect();
  if (!frame.height || !control.height) return null;
  const scale = shell.offsetHeight ? frame.height / shell.offsetHeight : 1;
  return (control.top + control.height / 2 - frame.top) / scale;
}
