import { describe, expect, it, vi } from "vitest";
import { dockingGeometry, dockingMetrics, windowToolbarCenter } from "./dockingGeometry";
import { tabSides } from "@app/shell/dockingLayout";
import { remCss } from "@misty-ui/desktop";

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
  it("keeps a floating gap matching the rail inset on both sides, rounding the top corners", () => {
    const { frame } = dockingGeometry(layout);
    const { gap, sideGap, paneRadius } = dockingMetrics;
    const seams = { top: gap, bottom: 0, left: sideGap, right: sideGap };
    for (const side of ["top", "right", "bottom", "left"] as const)
      expect(frame[`--pane-seam-${side}`]).toBe(remCss(seams[side]));
    expect(frame[`--pane-corner-top-${tabs}`]).toBe(remCss(sideGap + paneRadius));
    expect(frame[`--pane-corner-top-${layout.navigation}`]).toBe(remCss(sideGap + paneRadius));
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

it("measures the title bar center in window coordinates, including scaled frames", () => {
  const frame = document.createElement("div");
  expect(windowToolbarCenter(frame)).toBeNull();
  const head = document.createElement("div");
  head.className = "misty-sidebar-head";
  const button = document.createElement("button");
  frame.append(head);
  head.append(button);
  Object.defineProperty(frame, "offsetHeight", { value: 600 });
  vi.spyOn(frame, "getBoundingClientRect").mockReturnValue(new DOMRect(0, 20, 900, 900));
  vi.spyOn(button, "getBoundingClientRect").mockReturnValue(new DOMRect(100, 32, 84, 54));
  expect(windowToolbarCenter(frame)).toBe(26);
});
