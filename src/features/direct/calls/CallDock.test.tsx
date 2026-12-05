import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { CallDock } from "./CallDock";
import { useCallSession, type CallWhere } from "./call_session_store";
import type { CallControls } from "./use_live_kit_call";

const where = (live: boolean): CallWhere => ({
  kind: "people",
  title: "Ana",
  live,
  canShow: true,
  open: vi.fn(),
  isHome: () => false,
});

const controls = (extra: Partial<CallControls> = {}) =>
  ({
    micOn: true,
    cameraOn: false,
    screenOn: false,
    reconnecting: false,
    toggleMic: vi.fn(),
    toggleCamera: vi.fn(),
    toggleScreen: vi.fn(),
    react: vi.fn(),
    leave: vi.fn(),
    ...extra,
  }) as unknown as CallControls;

const publish = (w: CallWhere | null, c: CallControls | null) =>
  useCallSession.getState().publish({
    where: w,
    controls: c,
    agent: null,
    nameOf: (id) => id,
    faceOf: () => undefined,
  });

afterEach(() => {
  cleanup();
  useCallSession.getState().clear();
});

it("shows nothing outside a call", () => {
  const { container } = render(<CallDock />);
  expect(container.textContent).toBe("");
});

it("shows the call it is in, opens it, turns the camera on and leaves, with no mic of its own", () => {
  const w = where(true);
  const c = controls();
  publish(w, c);
  render(<CallDock />);
  expect(screen.getByText("Voice connected")).toBeTruthy();
  expect(screen.getByText("Ana")).toBeTruthy();
  fireEvent.click(screen.getByText("Voice connected"));
  expect(w.open).toHaveBeenCalled();
  expect(screen.queryByRole("button", { name: "Mute" })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Turn camera on" }));
  expect(c.toggleCamera).toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: /leave|hang up|end/i }));
  expect(c.leave).toHaveBeenCalled();
});

it("says when it is connecting or reconnecting", () => {
  publish(where(false), controls({ micOn: false }));
  render(<CallDock />);
  expect(screen.getByText("Connecting")).toBeTruthy();
  cleanup();
  publish(where(true), controls({ reconnecting: true }));
  render(<CallDock />);
  expect(screen.getByText("Reconnecting")).toBeTruthy();
});
