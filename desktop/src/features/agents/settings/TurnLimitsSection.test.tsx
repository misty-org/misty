import { afterEach, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";

const settings = vi.hoisted(() => ({
  updateSetting: vi.fn(),
  ready: true,
  agent: {} as Record<string, unknown>,
}));
vi.mock("@/features/settings", () => ({
  DesktopSettingsRow: ({ children }: { children: React.ReactNode }) => <div>{children}</div>,
  useSettingsStore: () => ({
    settings: { document: { agent: settings.agent } },
    updateSetting: settings.updateSetting,
  }),
  useDevicePreferences: (select: (state: { ready: boolean }) => boolean) => select(settings),
}));
vi.mock("@/features/settings/SettingsControls", () => ({
  DropdownControl: () => null,
  SwitchControl: () => null,
}));
import { TurnLimitsSection } from "./TurnLimitsSection";
afterEach(cleanup);

it("lets a person limit local worker depth and respects a locked device", () => {
  const { rerender } = render(<TurnLimitsSection />);
  const depth = () => within(screen.getByRole("radiogroup", { name: "Nested worker depth" }));
  expect(depth().getByRole("radio", { name: "4" }).getAttribute("aria-checked")).toBe("true");
  fireEvent.click(depth().getByRole("radio", { name: "1" }));
  expect(settings.updateSetting).toHaveBeenCalledWith("agent", "nested_worker_max_depth", 1);
  settings.ready = false;
  settings.agent.nested_worker_max_depth = 1;
  rerender(<TurnLimitsSection />);
  expect(depth().getByRole("radio", { name: "1" }).getAttribute("aria-checked")).toBe("true");
  fireEvent.click(depth().getByRole("radio", { name: "3" }));
  expect(settings.updateSetting).toHaveBeenCalledOnce();
});
