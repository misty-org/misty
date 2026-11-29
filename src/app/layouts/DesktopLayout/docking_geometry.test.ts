import { describe, expect, it } from "vitest";
import { dockingGeometry, dockingMetrics } from "./docking_geometry";
import { tabSides } from "@/app/shell/docking_layout";
import { remCss } from "@misty/ui";

describe.each(tabSides)("tabs on the %s", (tabs) => {
  const layout = { tabs, navigation: tabs === "left" ? ("right" as const) : ("left" as const) };
  it("keeps one titlebar row and lets the content span the window", () => {
    const geometry = dockingGeometry(layout);
    expect(geometry.content).toEqual({ gridColumn: 2, gridRow: "1 / 4" });
    expect(geometry.frame.gridTemplateColumns).toBe("0px minmax(0, 1fr) 0px");
    expect(geometry.frame.gridTemplateRows).toBe(
      `${remCss(dockingMetrics.titlebar)} 0px minmax(0, 1fr) 0px`,
    );
  });
  it("runs the page flush to the window's far edge and bottom, rounding only toward the sidebar's top", () => {
    const { frame } = dockingGeometry(layout);
    const { gap, paneRadius } = dockingMetrics;
    const seams = { top: gap, bottom: 0, [tabs]: gap, [layout.navigation]: 0 };
    for (const side of ["top", "right", "bottom", "left"] as const)
      expect(frame[`--pane-seam-${side}`]).toBe(remCss(seams[side]));
    expect(frame[`--pane-corner-top-${tabs}`]).toBe(remCss(gap + paneRadius));
    expect(frame[`--pane-corner-top-${layout.navigation}`]).toBe(remCss(0));
    expect(frame[`--pane-corner-bottom-${tabs}`]).toBe(remCss(0));
    expect(frame[`--pane-corner-bottom-${layout.navigation}`]).toBe(remCss(0));
    expect(frame["--pane-seam-color"]).toBe("transparent");
  });
});

it("sizes the tab sidebar from the dragged width", () => {
  expect(
    dockingGeometry({ navigation: "right", tabs: "left", sideTabsWidth: 320 }).frame[
      "--shell-side-tabs"
    ],
  ).toBe("20rem");
});
