import { remCss } from "@misty-ui/desktop";
import { dockingMetrics } from "@/desktop/shell/DesktopLayout/panes/dockingGeometry";

export const barHeight = dockingMetrics.spaceBar;
export const slideMs = 150;
export const openHeight = `calc(var(--shell-edge, calc(var(--spacing) * 1.5)) + ${remCss(barHeight)})`;
export const closedHeight =
  "calc(var(--shell-edge, calc(var(--spacing) * 1.5)) - var(--shell-gap, var(--spacing)))";
