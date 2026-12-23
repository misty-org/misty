import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { DropdownMenu, DropdownMenuContent, DropdownMenuTrigger, notify } from "@misty/ui";

vi.mock("./terminal_api", () => ({ terminalAPI: { close: vi.fn(async () => {}) } }));
vi.mock("@misty/ui", async (original) => ({
  ...(await original<object>()),
  notify: vi.fn(),
}));

import { KeptTerminals, terminalWorkers } from "./KeptTerminals";
import { terminalAPI } from "./terminal_api";
import { useTerminalStore } from "./terminal_store";

const kept = (id: string, extra: Partial<{ title: string; shown: boolean }> = {}) => ({
  id,
  folder: "/work/app",
  title: extra.title ?? null,
  running: true,
  shown: extra.shown ?? false,
});

beforeEach(() => {
  useTerminalStore.setState({
    tabsByChat: { "chat-1": [{ id: "in-a-tab", folder: "/work/app" }] },
    activeByChat: {},
    launchTabs: {},
  });
});
afterEach(cleanup);

describe("terminals no tab shows", () => {
  it("lists only the host's terminals that no tab or window shows", () => {
    render(
      <DropdownMenu open>
        <DropdownMenuTrigger>Open a pane</DropdownMenuTrigger>
        <DropdownMenuContent>
          <KeptTerminals
            terminalChat="chat-1"
            kept={[
              kept("in-a-tab"),
              kept("in-a-window", { shown: true }),
              kept("left-behind", { title: "npm run dev" }),
              kept("untitled"),
            ]}
          />
        </DropdownMenuContent>
      </DropdownMenu>,
    );
    expect(screen.getByText("npm run dev")).toBeTruthy();
    expect(screen.getByText("app")).toBeTruthy();
    expect(screen.getAllByRole("menuitem")).toHaveLength(2);
  });

  it("says so when a terminal couldn't be closed", async () => {
    vi.mocked(terminalAPI.close).mockRejectedValueOnce(
      new Error("That terminal belongs to another window."),
    );
    render(
      <DropdownMenu open>
        <DropdownMenuTrigger>Open a pane</DropdownMenuTrigger>
        <DropdownMenuContent>
          <KeptTerminals terminalChat="chat-1" kept={[kept("left-behind", { title: "shell" })]} />
        </DropdownMenuContent>
      </DropdownMenu>,
    );
    fireEvent.keyDown(screen.getByRole("menuitem", { name: "shell" }), { key: "ArrowRight" });
    fireEvent.click(await screen.findByText("Close terminal"));
    await waitFor(() =>
      expect(notify).toHaveBeenCalledWith({
        message: "That terminal belongs to another window.",
        tone: "error",
      }),
    );
    expect(terminalAPI.close).toHaveBeenCalledWith("left-behind");
  });

  it("shows nothing when every terminal has its tab", () => {
    const { container } = render(<KeptTerminals terminalChat="chat-1" kept={[kept("in-a-tab")]} />);
    expect(container.textContent).toBe("");
  });

  it("marks a tab only while one of Misty's engines works or waits in it", () => {
    const live = { id: "t", agent: "claude", title: null };
    expect(terminalWorkers({ ...live, state: "working" })?.[0]).toMatchObject({
      id: "claude",
      name: "Claude Code",
      doing: "Working",
    });
    expect(terminalWorkers({ ...live, state: "blocked" })?.[0]?.doing).toBe("Waiting for you");
    expect(terminalWorkers({ ...live, state: "idle" })).toBeUndefined();
    expect(terminalWorkers({ ...live, agent: "aider", state: "working" })).toBeUndefined();
    expect(terminalWorkers(undefined)).toBeUndefined();
  });
});
