import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@/shared/lib/device_setting", async () => {
  const { create } = await import("zustand");
  return {
    createDeviceSetting: (options: { defaults: unknown }) =>
      create<{ value: unknown; set(change: (v: unknown) => unknown): void }>((set, get) => ({
        value: options.defaults,
        set: (change) => set({ value: change(get().value) }),
      })),
  };
});

import { AgentBrowserPip } from "./AgentBrowserPip";
import { useAgentBrowser } from "./agent_browser_store";

const view = (id: string, extra: Record<string, unknown> = {}) => ({
  id,
  label: id,
  taskId: "t",
  tabs: [],
  shownScope: "",
  status: "done",
  lastActed: 0,
  ...extra,
});

function seed(views: unknown[], extra: Record<string, unknown> = {}) {
  useAgentBrowser.setState({
    chats: {
      c1: {
        conversationId: "c1",
        views,
        shownView: "v1",
        expanded: false,
        detached: true,
        ...extra,
      } as never,
    },
    tabs: {},
  });
}

beforeEach(() => seed([view("v1", { picture: "one.png", status: "working" }), view("v2")]));
afterEach(cleanup);

describe("AgentBrowserPip", () => {
  it("shows nothing unless the browser was shrunk to a picture", () => {
    seed([view("v1")], { detached: false });
    const { container } = render(<AgentBrowserPip conversationId="c1" onDock={vi.fn()} />);
    expect(container.textContent).toBe("");
    expect(render(<AgentBrowserPip onDock={vi.fn()} />).container.textContent).toBe("");
  });

  it("flips between the agent's views and docks back", () => {
    const onDock = vi.fn();
    render(<AgentBrowserPip conversationId="c1" onDock={onDock} />);
    expect(screen.getByText("1 of 2")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Next view" }));
    expect(useAgentBrowser.getState().chats.c1!.shownView).toBe("v2");
    fireEvent.click(screen.getByRole("button", { name: "Previous view" }));
    expect(useAgentBrowser.getState().chats.c1!.shownView).toBe("v1");
    fireEvent.click(screen.getAllByRole("button", { name: "Back to the browser panel" }).at(-1)!);
    expect(onDock).toHaveBeenCalled();
  });

  it("closes the agent browser", () => {
    seed([view("v1")]);
    render(<AgentBrowserPip conversationId="c1" onDock={vi.fn()} />);
    expect(screen.queryByRole("button", { name: "Next view" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Close the agent browser" }));
    expect(useAgentBrowser.getState().chats.c1).toMatchObject({ detached: false, hidden: true });
  });
});
