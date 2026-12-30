import { afterEach, expect, it, vi } from "vitest";
import {
  hubRoute,
  hubSectionRoute,
  isHubSection,
  movedSettingsRoute,
  openHubSection,
} from "./hub_route";
import { openRouteEvent } from "./open_route";

const seen = vi.fn();
const listen = (event: Event) => seen((event as CustomEvent).detail.route);
afterEach(() => {
  window.removeEventListener(openRouteEvent, listen);
  seen.mockClear();
});

it("gives each part an address, and each section that left Settings its place in one", () => {
  expect(hubRoute("git")).toBe("/hub?part=git");
  expect(hubRoute("extensions", { tab: "all" })).toBe("/hub?part=extensions&tab=all");
  expect(hubSectionRoute("engines-clis")).toBe("/hub?part=agents&at=engines-clis");
  expect(hubSectionRoute("files-s3")).toBe("/hub?part=storage&at=files-s3");
  expect(hubSectionRoute("agents-behavior", "Model routing")).toBe(
    "/hub?part=agents&at=agents-behavior&row=Model+routing",
  );
  expect(isHubSection("mcp-servers")).toBe(true);
  expect(isHubSection("shortcuts")).toBe(false);
  expect(isHubSection("toString")).toBe(false);
});

it("knows the old address of what moved", () => {
  expect(movedSettingsRoute("/settings/maintenance?x=1")).toBe("/hub?part=health&at=maintenance");
  expect(movedSettingsRoute("/settings/connected-apps")).toBe(
    "/hub?part=extensions&at=connected-apps",
  );
  expect(movedSettingsRoute("/settings/files-s3")).toBe("/hub?part=storage&at=files-s3");
  expect(movedSettingsRoute("/settings/general")).toBeUndefined();
  expect(movedSettingsRoute("/hub/health")).toBeUndefined();
});

it("opens a section in the window", () => {
  window.addEventListener(openRouteEvent, listen);
  openHubSection("maintenance");
  expect(seen).toHaveBeenCalledExactlyOnceWith("/hub?part=health&at=maintenance");
});
