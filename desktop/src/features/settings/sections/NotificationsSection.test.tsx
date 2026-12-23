import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { FormFactorProvider } from "@misty/ui";
import { afterEach, describe, expect, it, vi } from "vitest";
import { settleDeviceSettings } from "@/tests/fake_device_settings";
import { useMessageNotices } from "@/shared/lib/message_notices";
import { useSoundPreferences } from "@/shared/lib/sound_preferences";
import { useDevicePreferences } from "@/features/settings/device-preferences/store";

const db = await vi.hoisted(async () =>
  (await import("@/tests/fake_device_settings")).fakeDeviceSettings(),
);
vi.mock("@/shared/platform/native_invoke", () => ({ invoke: db.invoke }));

vi.mock("@/features/settings/mobile_push", () => ({
  getPushCapability: vi.fn().mockResolvedValue("not-asked"),
  requestPushPermission: vi.fn().mockResolvedValue("ready"),
}));

vi.mock("./PreferenceRow", () => ({
  PreferenceRow: () => null,
}));

import { NotificationsSection } from "./NotificationsSection";
import { soundPreviewPort } from "@/features/settings/sound_previews";

describe("NotificationsSection", () => {
  afterEach(() => {
    cleanup();
    vi.useRealTimers();
    useDevicePreferences.setState({ state: null });
  });

  it("saves each switch independently, preserving message settings and explicit previews", async () => {
    db.write("message-notices", { sound: false, spaces: "all", muted: ["s1"] });
    db.write("sound-preferences", { leave: false });
    await Promise.all([useMessageNotices.getState().load(), useSoundPreferences.getState().load()]);
    const play = vi.fn<ReturnType<typeof soundPreviewPort.get>>(() => new Promise(() => undefined));
    soundPreviewPort.provide(play);
    render(<NotificationsSection />);
    const toggle = (name: string) => screen.getByRole("switch", { name });
    expect(toggle("Message sound").getAttribute("aria-checked")).toBe("false");
    expect(toggle("You left a call sound").getAttribute("aria-checked")).toBe("false");
    fireEvent.click(toggle("Message sound"));
    fireEvent.click(toggle("Microphone muted sound"));
    fireEvent.click(toggle("Agent finished sound"));
    await act(settleDeviceSettings);
    expect(db.read("message-notices")).toMatchObject({ sound: true, spaces: "all", muted: ["s1"] });
    expect(db.read("sound-preferences")).toEqual({
      agentFinished: false,
      agentNeedsInput: true,
      mute: false,
      unmute: true,
      join: true,
      leave: false,
      personJoined: true,
      personLeft: true,
    });
    expect(play).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Play microphone muted sound" }));
    expect(play).toHaveBeenCalledWith("mute", expect.any(AbortSignal));
    expect(toggle("Microphone muted sound").getAttribute("aria-checked")).toBe("false");
  });

  it("keeps agent choices while the master sound switch is off", () => {
    useDevicePreferences.setState({
      state: { version: 3, values: { "agents.run_sounds": false } },
    });
    render(<NotificationsSection />);
    const finished = screen.getByRole("switch", { name: "Agent finished sound" });
    const checked = finished.getAttribute("aria-checked");
    expect(finished.hasAttribute("disabled")).toBe(true);
    expect(
      screen.getByRole("switch", { name: "Agent needs input sound" }).hasAttribute("disabled"),
    ).toBe(true);
    expect(screen.getByRole("switch", { name: "Message sound" }).hasAttribute("disabled")).toBe(
      false,
    );
    act(() =>
      useDevicePreferences.setState({
        state: { version: 3, values: { "agents.run_sounds": true } },
      }),
    );
    expect(finished.hasAttribute("disabled")).toBe(false);
    expect(finished.getAttribute("aria-checked")).toBe(checked);
  });

  it("previews one sound at a time and stops on request or when settings close", () => {
    const play = vi.fn<ReturnType<typeof soundPreviewPort.get>>(
      () => new Promise<void>(() => undefined),
    );
    soundPreviewPort.provide(play);
    const view = render(<NotificationsSection />);
    expect(play).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Play new message sound" }));
    expect(play).toHaveBeenCalledWith("message", expect.any(AbortSignal));
    const first = play.mock.calls[0];
    fireEvent.click(screen.getByRole("button", { name: "Play agent finished sound" }));
    expect(first[1].aborted).toBe(true);
    fireEvent.click(screen.getByRole("button", { name: "Stop agent finished sound" }));
    expect(play.mock.calls[1][1].aborted).toBe(true);
    fireEvent.click(screen.getByRole("button", { name: "Play all" }));
    view.unmount();
    expect(play.mock.calls[2][1].aborted).toBe(true);
  });

  it("plays each of the nine previews in order on touch and lets you stop between clips", async () => {
    vi.useFakeTimers();
    const play = vi.fn<ReturnType<typeof soundPreviewPort.get>>().mockResolvedValue(undefined);
    soundPreviewPort.provide(play);
    render(
      <FormFactorProvider value="touch">
        <NotificationsSection />
      </FormFactorProvider>,
    );
    fireEvent.click(screen.getByRole("button", { name: "Play all" }));
    await act(async () => {
      await vi.advanceTimersByTimeAsync(100);
    });
    fireEvent.click(screen.getByRole("button", { name: "Stop all" }));
    await act(async () => {
      await vi.advanceTimersByTimeAsync(4000);
    });
    expect(play).toHaveBeenCalledOnce();
    play.mockClear();
    fireEvent.click(screen.getByRole("button", { name: "Play all" }));
    await act(async () => {
      await vi.advanceTimersByTimeAsync(4000);
    });
    expect(play.mock.calls.map(([id]) => id)).toEqual([
      "message",
      "agentFinished",
      "agentNeedsInput",
      "join",
      "leave",
      "personJoined",
      "personLeft",
      "mute",
      "unmute",
    ]);
    expect(screen.getByRole("button", { name: "Play all" })).toBeTruthy();
  });

  it("uses device wording for Do not disturb on touch", () => {
    render(
      <FormFactorProvider value="touch">
        <NotificationsSection />
      </FormFactorProvider>,
    );
    expect(
      screen.getByText("Silence message, task, and agent notifications on this device."),
    ).toBeTruthy();
  });

  it("uses device wording for Do not disturb on pointer", () => {
    render(
      <FormFactorProvider value="desktop">
        <NotificationsSection />
      </FormFactorProvider>,
    );
    expect(
      screen.getByText("Silence message, task, and agent notifications on this device."),
    ).toBeTruthy();
  });
});
