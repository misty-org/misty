import { act, cleanup, render } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const host = vi.hoisted(() => ({
  report: vi.fn(),
  notify: vi.fn(),
}));

vi.mock("@/shared/platform/systemErrors", () => ({ reportSystemError: host.report }));
vi.mock("@/features/settings", async () => {
  const { create } = await import("zustand");
  return {
    useSettingsStore: create(() => ({
      error: null as string | null,
      message: null as string | null,
    })),
  };
});
vi.mock("@misty-ui/desktop", async (importOriginal) => ({
  ...(await importOriginal<Record<string, unknown>>()),
  notify: host.notify,
}));

const { AppNoticePublisher } = await import("./AppNoticePublisher");
const { useAppStore } = await import("@/shell");
const { useSettingsStore } = await import("@/features/settings");

beforeEach(() => {
  vi.useFakeTimers();
  host.report.mockClear();
  host.notify.mockClear();
  useAppStore.setState({ error: null, message: null });
  useSettingsStore.setState({ error: null, message: null });
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe("app notices", () => {
  it("reports errors once each and clears them after a while", () => {
    render(<AppNoticePublisher />);
    act(() => useAppStore.setState({ error: "Database locked" }));
    expect(host.report).toHaveBeenCalledWith({
      title: "Misty encountered a problem",
      error: "Database locked",
      scope: "app-notice:app",
    });
    act(() => useSettingsStore.setState({ error: "  Couldn't save  " }));
    expect(host.report).toHaveBeenLastCalledWith(
      expect.objectContaining({ title: "Settings encountered a problem", error: "Couldn't save" }),
    );
    expect(host.report).toHaveBeenCalledTimes(2);
    act(() => void vi.advanceTimersByTime(5500));
    expect(useAppStore.getState().error).toBeNull();
    expect(useSettingsStore.getState().error).toBeNull();
  });

  it("shows messages as notices that clear themselves when dismissed", () => {
    render(<AppNoticePublisher />);
    act(() => useAppStore.setState({ message: "Saved to Files" }));
    act(() => useSettingsStore.setState({ message: "Theme changed" }));
    expect(host.notify).toHaveBeenCalledTimes(2);
    const [app, settings] = host.notify.mock.calls.map(([notice]) => notice);
    expect(app).toMatchObject({ id: "app:message", message: "Saved to Files" });
    act(() => app.onDismiss());
    act(() => settings.onDismiss());
    expect(useAppStore.getState().message).toBeNull();
    expect(useSettingsStore.getState().message).toBeNull();
  });

  it("shows the same message again once it was cleared in between", () => {
    render(<AppNoticePublisher />);
    act(() => useAppStore.setState({ message: "Copied" }));
    act(() => useAppStore.setState({ message: "   " }));
    act(() => useAppStore.setState({ message: "Copied" }));
    expect(host.notify).toHaveBeenCalledTimes(2);
  });
});
