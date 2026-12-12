import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@/native/invoke", () => ({ invoke }));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => true }));
vi.mock("@/features/agents/personal/agent_account", () => ({ agentAccountId: () => "ana" }));
vi.mock("@/features/agents/channel-threads/thread_store", () => ({
  findThreadPlace: (id: string) => (id === "thread-1" ? { channelId: "chan-1" } : undefined),
}));

import { AlwaysGrantRows } from "./AlwaysGrantRows";

const grant = { engine: "claude", kind: "command", rule: "Bash(make test)", createdMs: 1 };
let kept = [grant];

beforeEach(() => {
  kept = [grant];
  invoke.mockReset().mockImplementation(async (command: string) => {
    if (command === "engine_always_grants") return kept;
    if (command === "engine_always_grant_remove") {
      kept = [];
      return true;
    }
    return undefined;
  });
});
afterEach(cleanup);

describe("Always grants in Activity › Environment", () => {
  it("lists what Always lets through for this agent channel and removes it", async () => {
    render(
      <TooltipProvider>
        <AlwaysGrantRows conversationId="thread-1" />
      </TooltipProvider>,
    );
    expect(await screen.findByText("Bash(make test)")).toBeTruthy();
    expect(invoke).toHaveBeenCalledWith("engine_always_grants", {
      account: "ana",
      channel: "chan-1",
    });
    fireEvent.contextMenu(screen.getByText("Bash(make test)"));
    fireEvent.click(await screen.findByRole("menuitem", { name: "Remove" }));
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("engine_always_grant_remove", {
        account: "ana",
        channel: "chan-1",
        engine: "claude",
        kind: "command",
        rule: "Bash(make test)",
      }),
    );
    await waitFor(() => expect(screen.queryByText("Bash(make test)")).toBeNull());
  });

  it("lists nothing outside an agent channel's thread", () => {
    const { container } = render(<AlwaysGrantRows conversationId="elsewhere" />);
    expect(container.textContent).toBe("");
    expect(invoke).not.toHaveBeenCalled();
  });
});
