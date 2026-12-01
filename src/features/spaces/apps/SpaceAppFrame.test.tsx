import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { RunningApp } from "./use_running_app";

const running = vi.hoisted(() => ({
  app: { status: "setup" } as RunningApp,
  retry: vi.fn(),
  connected: false,
}));
const stage = vi.hoisted(() => ({ props: null as null | Record<string, unknown> }));

vi.mock("./use_running_app", () => ({ useRunningApp: () => running }));
vi.mock("./AppPageStage", () => ({
  AppPageStage: (props: Record<string, unknown>) => {
    stage.props = props;
    return <div>App page</div>;
  },
}));

import { NoticeViewport, TooltipProvider } from "@misty/ui";
import { useAppControl } from "./app_screen";
import { SpaceAppFrame } from "./SpaceAppFrame";

const ready = (): RunningApp => ({
  status: "ready",
  manifest: {} as never,
  instance: "inst",
  start: vi.fn(),
  leave: vi.fn(),
  save: vi.fn(),
});

function frame(active = true) {
  return render(
    <TooltipProvider>
      <SpaceAppFrame
        spaceId="s1"
        appId="sketch"
        appName="Sketch"
        version="1.0.0"
        approved={[]}
        makeHandlers={vi.fn()}
        active={active}
      />
      <NoticeViewport />
    </TooltipProvider>,
  );
}

beforeEach(() => {
  running.app = { status: "setup" };
  running.connected = false;
  running.retry.mockReset();
  stage.props = null;
  useAppControl.setState({ agents: {}, crew: {}, held: {}, fast: {} });
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe("SpaceAppFrame", () => {
  it("shows nothing while the tab isn't active", () => {
    running.app = ready();
    const { container } = frame(false);
    expect(container.textContent).toBe("");
  });

  it("says why the app failed and tries again", () => {
    running.app = { status: "failed", error: "No network" };
    frame();
    expect(screen.getByText("No network")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(running.retry).toHaveBeenCalled();
  });

  it("puts the running app on its stage", () => {
    running.app = ready();
    frame();
    expect(screen.getByText("App page")).toBeTruthy();
    expect(stage.props).toMatchObject({ spaceId: "s1", appId: "sketch", instance: "inst" });
  });

  it("says the app never connected when its page has a channel and stays silent", async () => {
    vi.useFakeTimers();
    running.app = ready();
    frame();
    act(() => (stage.props!.onChannel as (channel: boolean) => void)(true));
    await act(() => vi.advanceTimersByTimeAsync(30_000));
    expect(screen.getByText("Sketch started but never connected to Misty.")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(running.retry).toHaveBeenCalled();
    expect(screen.getByText("App page")).toBeTruthy();
  });

  it("offers to hand control back to the agent the person took it from", async () => {
    running.app = ready();
    useAppControl.setState({
      agents: { inst: { agentId: "a", name: "Scout", x: 0, y: 0 } },
      held: { inst: true },
    });
    frame();
    expect(await screen.findByText("You have control of Sketch. Scout is waiting.")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Hand back" }));
    expect(useAppControl.getState().held.inst).toBeUndefined();
  });
});
