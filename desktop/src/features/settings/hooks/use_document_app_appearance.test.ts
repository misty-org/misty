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

const root = document.documentElement;

function settle(appearance: Record<string, unknown>) {
  useSettingsStore.setState({ settings: { path: "test", document: { appearance } } } as never);
}

beforeEach(() => {
  setAppZoom(1);
});

afterEach(() => {
  registerPreferenceWriter(null);
  vi.useRealTimers();
});

describe("how the window looks, from the device's settings", () => {
  it("marks reduced motion on the page", () => {
    settle({ reduce_motion: true });
    renderHook(() => useDocumentAppAppearance());
    expect(root.dataset.reduceMotion).toBe("true");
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
