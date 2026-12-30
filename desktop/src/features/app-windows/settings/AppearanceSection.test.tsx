import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type * as SettingsControlsModule from "@/features/settings/SettingsControls";
import type { SettingsContentProps } from "@/features/settings/settings_types";
import { SettingsPageScope } from "@/features/settings/device-preferences/SettingScope";
import { useDevicePreferences } from "@/features/settings/device-preferences/store";
import { AppearanceSection, WindowSection } from "./AppearanceSection";

const zoomMocks = vi.hoisted(() => ({
  current: 1,
  setAppZoom: vi.fn(),
}));

vi.mock("@/shared/hooks/use_app_zoom", () => ({
  appZoomToStoredScale: (zoom: number) => Math.round(zoom * 110) / 100,
  appZoomMin: 0.8,
  appZoomMax: 2,
  appZoomStep: 0.1,
  setAppZoom: zoomMocks.setAppZoom,
  useAppZoomValue: () => zoomMocks.current,
}));

vi.mock("@/features/settings/SettingsControls", async () => {
  const actual = await vi.importActual<typeof SettingsControlsModule>(
    "@/features/settings/SettingsControls",
  );
  return {
    ...actual,
    SliderControl: (props: {
      value: number;
      min: number;
      format?: (value: number) => string;
      onChange?: (value: number) => void;
      onCommit: (value: number) => void;
    }) => {
      if (props.min !== 0.8) return null;
      return (
        <div>
          <output>{props.format?.(props.value) ?? props.value}</output>
          <button type="button" onClick={() => props.onChange?.(1.1)}>
            Preview zoom
          </button>
          <button type="button" onClick={() => props.onCommit(1.1)}>
            Commit zoom
          </button>
        </div>
      );
    },
  };
});

describe("AppearanceSection app zoom", () => {
  afterEach(cleanup);
  const onSettingChange = vi.fn();
  const props: SettingsContentProps = {
    document: {},
    launchOnLogin: null,
    working: false,
    onSettingChange,
    onLoad: vi.fn(async () => undefined),
    onShortcutChange: vi.fn(async () => undefined),
    onShortcutReassign: vi.fn(async () => undefined),
    onResetShortcuts: vi.fn(async () => undefined),
    shortcuts: null,
    app: null,
  };

  beforeEach(() => {
    zoomMocks.current = 1;
    zoomMocks.setAppZoom.mockClear();
    onSettingChange.mockClear();
  });

  it("previews the percentage without moving the slider, then applies on commit", async () => {
    render(<WindowSection {...props} />);
    expect(screen.getByText("100%")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Preview zoom" }));
    expect(screen.getByText("110%")).toBeTruthy();
    expect(zoomMocks.setAppZoom).not.toHaveBeenCalled();
    expect(onSettingChange).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole("button", { name: "Commit zoom" }));
    expect(zoomMocks.setAppZoom).toHaveBeenCalledWith(1.1);
    expect(onSettingChange).toHaveBeenCalledWith("appearance", "app_zoom", 1.21);
  });

  it("offers Reset only while zoom differs from its default, and resets the value", () => {
    const edit = vi.fn(async () => {});
    useDevicePreferences.setState({
      ready: true,
      edit,
      state: { version: 3, values: { "app.zoom": 2 } },
    });
    const view = render(
      <SettingsPageScope.Provider value={{ page: "display", owner: "device" }}>
        <AppearanceSection {...props} />
        <WindowSection {...props} />
      </SettingsPageScope.Provider>,
    );
    fireEvent.click(screen.getByRole("button", { name: "Reset App zoom to default" }));
    expect(edit).toHaveBeenCalledWith("app.zoom", undefined, { stage: true });
    expect(screen.queryByRole("button", { name: "Reset Theme to default" })).toBeNull();
    view.unmount();
  });

  it("switches the theme through account settings", () => {
    render(<AppearanceSection {...props} />);
    fireEvent.click(screen.getByRole("radio", { name: "Light" }));
    expect(onSettingChange).toHaveBeenCalledWith("appearance", "theme_mode", "light");
  });

  it("leaves navigation visibility in Layout settings", () => {
    render(
      <AppearanceSection {...props} document={{ appearance: { navigator_compact: false } }} />,
    );
    expect(screen.queryByRole("switch", { name: "Compact navigation" })).toBeNull();
    expect(screen.queryByRole("switch", { name: "Auto-hide navigation" })).toBeNull();
  });

  it("opens the workspace color editor from Appearance and can leave without saving", () => {
    render(<AppearanceSection {...props} />);
    fireEvent.click(screen.getByRole("button", { name: "Quick colors" }));
    expect(screen.getByRole("dialog", { name: "Theme editor" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("always shows the Screensaver setting even without a video background", () => {
    render(<AppearanceSection {...props} />);
    expect(screen.getByText("Screensaver")).toBeTruthy();
  });
});
