import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { NoticeViewport, TooltipProvider } from "@misty-ui/desktop";

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(async () => undefined),
  remember: vi.fn(async () => undefined),
}));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@/features/agents/grants/localSiteGrants", () => ({
  rememberSiteGrant: mocks.remember,
}));
vi.mock("@/features/agents/personal/agentAccount", () => ({
  startTellingNativeTheAccount: vi.fn(),
}));
vi.mock("@/shared/lib/liveAgentsPort", () => ({
  liveAgentName: (id: string) => (id === "a1" ? "Scout" : ""),
}));

const { useActionQuestions } = await import("./actionQuestions");
const { AgentActionQuestions } = await import("./AgentActionQuestions");

const question = (over: Record<string, unknown> = {}) => ({
  id: "q1",
  kind: "payment",
  control: "Buy now",
  reason: "It costs $5.",
  site: "shop.test",
  origin: "https://shop.test",
  rememberable: true,
  agentId: "a1",
  taskId: "t1",
  ...over,
});

const ui = () =>
  render(
    <TooltipProvider>
      <AgentActionQuestions ofBot={(asked) => <p>Bot asks: {asked.summary}</p>} />
      <NoticeViewport />
    </TooltipProvider>,
  );

beforeEach(() => {
  mocks.invoke.mockReset().mockResolvedValue(undefined);
  mocks.remember.mockReset().mockResolvedValue(undefined);
  useActionQuestions.setState({ items: [] });
});
afterEach(cleanup);

describe("AgentActionQuestions", () => {
  it("shows nothing while no agent needs an OK", () => {
    const { container } = ui();
    expect(container.textContent).toBe("");
  });

  it("asks for an OK with what and why, and accepts it", async () => {
    useActionQuestions.setState({ items: [question()] as never });
    ui();
    expect(screen.getByRole("group", { name: "Agent needs your OK" })).toBeTruthy();
    expect(screen.getByText(/Scout wants to pay or buy on shop.test: Buy now\./)).toBeTruthy();
    expect(
      screen.getByText(/It costs \$5\. Always allow pay or buy on https:\/\/shop.test/),
    ).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Accept and continue" }));
    await waitFor(() =>
      expect(mocks.invoke).toHaveBeenCalledWith("agent_action_confirm", { id: "q1", allow: true }),
    );
    await waitFor(() => expect(screen.queryByRole("group")).toBeNull());
  });

  it("leaves what a Bot asks to the Bot's own card, with no plain answer here", () => {
    const asked = (id: string, bot_id: string) =>
      question({
        id,
        question: {
          id,
          bot_id,
          kind: "sign_in",
          action: "browser.sign_in",
          summary: `Sign in for ${id}`,
          details: {},
          taint_sources: [],
          from: [],
          state: "pending",
          expires_at: "2099-01-01T00:00:00Z",
        },
      });
    useActionQuestions.setState({ items: [asked("q1", "b1"), asked("q2", "")] as never });
    ui();
    expect(screen.getByText("Bot asks: Sign in for q1")).toBeTruthy();
    // Nobody signed in by pressing a button, whoever asks.
    expect(screen.getAllByRole("button").map((button) => button.textContent)).toEqual([
      "Don’t allow",
    ]);
  });

  it("remembers the site when asked", async () => {
    useActionQuestions.setState({ items: [question()] as never });
    ui();
    fireEvent.click(screen.getByRole("button", { name: "Accept and remember" }));
    await waitFor(() => expect(mocks.remember).toHaveBeenCalled());
  });

  it("denies, showing the full details of a long request, for an unknown agent", async () => {
    useActionQuestions.setState({
      items: [
        question({
          agentId: "ghost",
          rememberable: false,
          control: "line one\nline two",
          reason: "",
        }),
      ] as never,
    });
    ui();
    expect(screen.getByText(/Your agent wants to pay or buy on shop.test:/)).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Accept and remember" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Deny" }));
    await waitFor(() =>
      expect(mocks.invoke).toHaveBeenCalledWith("agent_action_confirm", { id: "q1", allow: false }),
    );
  });

  it("says when an answer comes too late, or a remembered approval fails, while others still wait", async () => {
    mocks.invoke.mockRejectedValueOnce(new Error("closed"));
    useActionQuestions.setState({
      items: [question(), question({ id: "q2", control: "Pay again" })] as never,
    });
    ui();
    fireEvent.click(screen.getAllByRole("button", { name: "Accept and continue" })[0]!);
    expect(await screen.findByText("That question already closed. Nothing was done.")).toBeTruthy();
    mocks.remember.mockRejectedValueOnce(new Error("disk"));
    useActionQuestions.setState({
      items: [question({ id: "q2" }), question({ id: "q3" })] as never,
    });
    fireEvent.click(screen.getAllByRole("button", { name: "Accept and remember" })[0]!);
    expect(
      await screen.findByText(
        "Misty couldn’t remember that approval, so nothing was done. Try again.",
      ),
    ).toBeTruthy();
  });
});
