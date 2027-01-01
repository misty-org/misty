import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@api/native/invoke", () => ({ invoke }));
vi.mock("@shared/platform/tauri", () => ({ hasTauriInternals: () => false }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => undefined) }));

import { ForceStopCard } from "./ForceStopCard";
import { noteUnresponsive, useUnresponsiveStops } from "./unresponsiveStops";

beforeEach(() => {
  invoke.mockReset();
  useUnresponsiveStops.setState({ runs: {} });
});
afterEach(cleanup);

describe("Force stop", () => {
  it("shows nothing while the engine answered its Stop", () => {
    const { container } = render(<ForceStopCard runId="run1" stopped engineName="Codex" />);
    expect(container.textContent).toBe("");
  });

  it("offers Force stop once the engine didn't answer, and ends it on a press", async () => {
    invoke.mockResolvedValue(true);
    noteUnresponsive("run1", true);
    render(<ForceStopCard runId="run1" stopped engineName="Codex" />);
    expect(screen.getByText("Codex hasn't stopped")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Force stop" }));
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("engine_force_stop", { runId: "run1" }),
    );
    await waitFor(() => expect(screen.queryByRole("button", { name: "Force stop" })).toBeNull());
  });

  it("goes when Misty stopped it by force itself", () => {
    noteUnresponsive("run1", true);
    render(<ForceStopCard runId="run1" stopped engineName="Codex" />);
    expect(screen.getByRole("button", { name: "Force stop" })).toBeTruthy();
    noteUnresponsive("run1", false);
    return waitFor(() => expect(screen.queryByRole("button", { name: "Force stop" })).toBeNull());
  });
});
