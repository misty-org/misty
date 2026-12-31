import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { NoticeViewport } from "@misty-ui/desktop";

const mocks = vi.hoisted(() => ({
  settings: vi.fn(),
  updateKeepAwake: vi.fn(),
  setKeepAwake: vi.fn(),
}));

vi.mock("@/features/agents/runs/invocations/api", () => ({
  aiSurfaceAPI: {
    settings: mocks.settings,
    updateKeepAwake: mocks.updateKeepAwake,
  },
}));
vi.mock("@/features/agents/runs/jobs/keepAwake", () => ({
  setKeepAwakeForAgents: mocks.setKeepAwake,
}));
vi.mock("@/features/settings", () => ({
  DesktopSettingsRow: (props: { label: string; children: React.ReactNode }) => (
    <section aria-label={props.label}>{props.children}</section>
  ),
}));

import { KeepAwakeSection } from "./KeepAwakeSection";

const ui = () =>
  render(
    <>
      <KeepAwakeSection />
      <NoticeViewport />
    </>,
  );

beforeEach(() => {
  mocks.settings.mockReset().mockResolvedValue({
    settings: { keep_awake_for_agents: false },
  });
  mocks.updateKeepAwake.mockReset().mockImplementation(async (value: boolean) => ({
    settings: { keep_awake_for_agents: value },
  }));
  mocks.setKeepAwake.mockClear();
});
afterEach(cleanup);

describe("KeepAwakeSection", () => {
  it("turns keeping computers awake on and tells native", async () => {
    ui();
    const toggle = await screen.findByRole("switch");
    await waitFor(() => expect((toggle as HTMLButtonElement).disabled).toBe(false));
    expect(toggle.getAttribute("aria-checked")).toBe("false");
    fireEvent.click(toggle);
    await waitFor(() => expect(mocks.setKeepAwake).toHaveBeenCalledWith(true));
    expect(screen.getByRole("switch").getAttribute("aria-checked")).toBe("true");
  });

  it("says when the choice couldn't be saved", async () => {
    mocks.updateKeepAwake.mockRejectedValue(new Error("offline"));
    ui();
    await waitFor(() =>
      expect((screen.getByRole("switch") as HTMLButtonElement).disabled).toBe(false),
    );
    fireEvent.click(screen.getByRole("switch"));
    expect(
      await screen.findByText("The keep-awake preference could not be saved. Try again."),
    ).toBeTruthy();
  });

  it("says when the settings couldn't load and keeps the control off", async () => {
    mocks.settings.mockRejectedValue(new Error("offline"));
    ui();
    expect(await screen.findByText("This setting couldn’t load.")).toBeTruthy();
    expect((screen.getByRole("switch") as HTMLButtonElement).disabled).toBe(true);
  });
});
