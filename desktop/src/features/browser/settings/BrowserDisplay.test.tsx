import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { serializeBounds } from "@/features/app-windows/page-runtime/browser_runtime_sets";
import { defaultDisplay, pageOrigin, presentationFor, viewportOptions } from "./browser_display";
import { useBrowserDisplay } from "@/features/browser/use_browser_display";

const settings = vi.hoisted(() => ({ document: {} as Record<string, unknown> }));
vi.mock("@/features/settings", () => ({
  useSettingsStore: (read: (state: unknown) => unknown) => read({ settings }),
  openSettings: vi.fn(),
}));

afterEach(() => {
  cleanup();
  settings.document = {};
});

it("uses only the presets and supported zoom steps without storing page locations", () => {
  const invalid = defaultDisplay({
    general: {
      browser_page_zoom: 97,
      browser_page_viewport: "invalid",
      browser_page_appearance: "auto",
    },
  });
  expect(presentationFor(invalid)).toEqual({ zoom: 100, appearance: "system" });
  expect(pageOrigin("file:///tmp/name")).toBeUndefined();
  expect(pageOrigin("https://user:pw@test.example")).toBeUndefined();
  expect(pageOrigin("https://test.example:9443/private?q=secret")).toBe(
    "https://test.example:9443",
  );
  expect(viewportOptions).toHaveLength(20);
  const bounds = { x: 0, y: 0, width: 800, height: 450 };
  const presentation = presentationFor({ ...invalid, viewport: "iphone-12-pro" });
  expect(presentation.viewport).toEqual([390, 844]);
  const current = serializeBounds({ ...bounds, presentation });
  expect(current).not.toBe(
    serializeBounds({ ...bounds, presentation: { ...presentation, zoom: 125 } }),
  );
  expect(current).not.toBe(
    serializeBounds({ ...bounds, presentation: { ...presentation, appearance: "dark" } }),
  );
  expect(current).not.toBe(serializeBounds({ ...bounds, presentation: presentationFor(invalid) }));
});

it("keeps site zoom above defaults, sizes per tab and clears overrides on a new Space", () => {
  settings.document = { general: { browser_page_zoom: 90 } };
  const here = { owner: "space-a", tab: "t1", url: "https://example.test/a" };
  const hook = renderHook(({ owner, tab, url }) => useBrowserDisplay(owner, tab, url), {
    initialProps: here,
  });
  const current = () => hook.result.current;
  act(() => {
    current().controls.zoom.onChange("125");
    current().controls.viewport.onChange("iphone-se");
    current().controls.appearance.onChange("dark");
  });
  expect(current().presentation).toEqual({ zoom: 125, appearance: "dark", viewport: [375, 667] });
  settings.document = { general: { browser_page_zoom: 150 } };
  hook.rerender({ ...here, tab: "t2", url: "https://example.test/other?private=1" });
  expect(current().presentation).toEqual({ zoom: 125, appearance: "system" });
  hook.rerender({ ...here, url: "http://example.test/a" });
  expect(current().presentation).toEqual({ zoom: 150, appearance: "dark", viewport: [375, 667] });
  hook.rerender(here);
  act(() => current().controls.onRotate?.());
  expect(current().presentation).toEqual({ zoom: 125, appearance: "dark", viewport: [667, 375] });
  act(() => current().controls.onResetZoom());
  expect(current().presentation).toEqual({ zoom: 150, appearance: "dark", viewport: [667, 375] });
  act(() => current().controls.onReset?.());
  expect(current().presentation).toEqual({ zoom: 150, appearance: "system" });
  act(() => current().controls.zoom.onChange("250"));
  hook.rerender({ ...here, owner: "space-b" });
  expect(current().presentation).toEqual({ zoom: 150, appearance: "system" });
  hook.rerender(here);
  expect(current().presentation).toEqual({ zoom: 150, appearance: "system" });
});
