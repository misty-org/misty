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
    reconnecting: false,
    toggleMic: vi.fn(),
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

it("shows the call it is in, opens it, mutes and leaves", () => {
  const w = where(true);
  const c = controls();
  publish(w, c);
  render(<CallDock />);
  expect(screen.getByText("In the call")).toBeTruthy();
  expect(screen.getByText("Ana")).toBeTruthy();
  fireEvent.click(screen.getByText("In the call"));
  expect(w.open).toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Mute" }));
  expect(c.toggleMic).toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: /leave|hang up|end/i }));
  expect(c.leave).toHaveBeenCalled();
});

it("says when it is connecting or reconnecting", () => {
  publish(where(false), controls({ micOn: false }));
  render(<CallDock />);
  expect(screen.getByText("Connecting")).toBeTruthy();
  expect(screen.getByRole("button", { name: "Unmute" })).toBeTruthy();
  cleanup();
  publish(where(true), controls({ reconnecting: true }));
  render(<CallDock />);
  expect(screen.getByText("Reconnecting")).toBeTruthy();
});
