import { renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => undefined) }));

import { useDocumentAppAppearance } from "./use_document_app_appearance";
import { useSettingsStore } from "@/features/settings/preferences/use_settings_store";
import { registerPreferenceWriter } from "@/features/settings/device-preferences/bridge";
import {
  appZoomChangedEvent,
  appZoomToStoredScale,
  getAppliedAppZoom,
  setAppZoom,
} from "@/shared/hooks/use_app_zoom";
import {
  msUntilNextNightLightSwitch,
  nightLightActive,
  nightLightTint,
} from "@/features/settings/preferences/night_light";

const root = document.documentElement;

function settle(appearance: Record<string, unknown>) {
  useSettingsStore.setState({ settings: { path: "test", document: { appearance } } } as never);
}

beforeEach(() => {
  setAppZoom(1);
  delete root.dataset.nightLight;
  root.style.removeProperty("--misty-night-light");
});

afterEach(() => {
  registerPreferenceWriter(null);
  vi.useRealTimers();
});

describe("how the window looks, from the device's settings", () => {
  it("marks compact mode and reduced motion on the page", () => {
    settle({ compact_mode_enabled: true, reduce_motion: true });
    renderHook(() => useDocumentAppAppearance());
    expect(root.dataset.compactMode).toBe("true");
    expect(root.dataset.reduceMotion).toBe("true");
  });

  it("tints the window warm while night light is on, and clears it when off", () => {
    settle({ night_light_mode: "on", night_light_warmth: 1 });
    const { unmount } = renderHook(() => useDocumentAppAppearance());
    expect(root.dataset.nightLight).toBe("true");
    expect(root.style.getPropertyValue("--misty-night-light")).toBe("#ff8a30");
    unmount();
    settle({ night_light_mode: "off" });
    renderHook(() => useDocumentAppAppearance());
    expect(root.dataset.nightLight).toBeUndefined();
  });

  it("follows a night light schedule as the time comes", () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "Date"] });
    vi.setSystemTime(new Date(2026, 10, 30, 20, 59, 0));
    settle({ night_light_mode: "scheduled", night_light_start: "21:00", night_light_end: "07:00" });
    renderHook(() => useDocumentAppAppearance());
    expect(root.dataset.nightLight).toBeUndefined();
    vi.advanceTimersByTime(60_000);
    expect(root.dataset.nightLight).toBe("true");
  });

  it("zooms to the saved size, and saves a zoom the person changes", async () => {
    const saved = vi.fn(async () => undefined);
    registerPreferenceWriter(saved);
    settle({ app_zoom: appZoomToStoredScale(1.2) });
    renderHook(() => useDocumentAppAppearance());
    expect(getAppliedAppZoom()).toBeCloseTo(1.2);
    setAppZoom(1.5);
    window.dispatchEvent(new Event(appZoomChangedEvent));
    expect(saved).toHaveBeenCalledWith("app.zoom", appZoomToStoredScale(1.5), undefined);
  });
});

describe("night light's clock", () => {
  const schedule = { startAt: "21:00", endAt: "07:00" };
  const at = (hours: number, minutes = 0) => new Date(2026, 10, 30, hours, minutes);

  it("is on across midnight and off in the day", () => {
    expect(nightLightActive("scheduled", schedule, at(23))).toBe(true);
    expect(nightLightActive("scheduled", schedule, at(6, 59))).toBe(true);
    expect(nightLightActive("scheduled", schedule, at(7))).toBe(false);
    expect(nightLightActive("scheduled", { startAt: "09:00", endAt: "17:00" }, at(12))).toBe(true);
    expect(nightLightActive("scheduled", { startAt: "09:00", endAt: "09:00" }, at(9))).toBe(false);
    expect(nightLightActive("scheduled", { startAt: "bad", endAt: "nope" }, at(22))).toBe(true);
    expect(nightLightActive("on", schedule, at(12))).toBe(true);
    expect(nightLightActive("off", schedule, at(23))).toBe(false);
  });

  it("wakes at the next switch, never sooner than a minute", () => {
    expect(msUntilNextNightLightSwitch(schedule, at(20, 0))).toBe(60 * 60_000);
    expect(msUntilNextNightLightSwitch(schedule, at(21, 0))).toBe(10 * 60 * 60_000);
    expect(msUntilNextNightLightSwitch({ startAt: "x", endAt: "y" }, at(12))).toBe(
      24 * 60 * 60_000,
    );
  });

  it("warms from white to amber", () => {
    expect(nightLightTint(0)).toBe("#ffffff");
    expect(nightLightTint(2)).toBe("#ff8a30");
    expect(nightLightTint(Number.NaN)).toBe(nightLightTint(0.5));
  });
});
