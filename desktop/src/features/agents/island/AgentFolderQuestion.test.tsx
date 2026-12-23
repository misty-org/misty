import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { NoticeViewport, TooltipProvider } from "@misty/ui";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));

vi.mock("@/shared/platform/native_invoke", () => ({ invoke: mocks.invoke }));
vi.mock("@/shared/lib/live_agents_port", () => ({
  liveAgentName: (id: string) => (id === "a1" ? "Atlas" : ""),
}));

const { useFolderQuestion } = await import("./folder_questions");
const { AgentFolderQuestion } = await import("./AgentFolderQuestion");

const question = {
  id: "q1",
  agentId: "a1",
  place: "Documents › Budget",
  path: "/Users/ana/Documents/Budget",
  change: false,
  computer: null as string | null,
  once: true,
};

const ui = (over: Partial<typeof question> = {}) => {
  useFolderQuestion.setState({ question: { ...question, ...over } });
  render(
    <TooltipProvider>
      <AgentFolderQuestion />
      <NoticeViewport />
    </TooltipProvider>,
  );
};
const button = (name: string) => screen.getByRole<HTMLButtonElement>("button", { name });
const settle = () => act(async () => void (await vi.advanceTimersByTimeAsync(600)));

beforeEach(() => {
  vi.useFakeTimers();
  mocks.invoke.mockReset().mockResolvedValue(null);
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe("AgentFolderQuestion", () => {
  it("names the agent, the folder and its full path, with yes on the right", () => {
    ui();
    expect(screen.getByText(/Atlas wants to read files in Documents › Budget\./)).toBeTruthy();
    expect(screen.getByText("/Users/ana/Documents/Budget")).toBeTruthy();
    expect(screen.getAllByRole("button").map((item) => item.textContent)).toEqual([
      "Don't allow",
      "Only this time",
      "Allow",
    ]);
  });

  it("says that a yes to changing is one to reading too", () => {
    ui({ change: true, once: false });
    expect(screen.getByText(/wants to change files in/)).toBeTruthy();
    expect(screen.getByText(/This lets it read them too\./)).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Only this time" })).toBeNull();
  });

  it("says which computer keeps the answer", () => {
    ui({ computer: "Studio" });
    expect(
      screen.getByText(/Misty on Studio remembers your answer\. Change it there/),
    ).toBeTruthy();
  });

  it.each([
    ["Allow", "allow"],
    ["Only this time", "once"],
    ["Don't allow", "deny"],
  ])("sends %s", async (name, said) => {
    ui();
    await settle();
    fireEvent.click(button(name));
    await settle();
    expect(mocks.invoke).toHaveBeenCalledWith("agent_folder_answer", { id: "q1", said });
    expect(screen.queryByText(/wants to/)).toBeNull();
  });

  it("doesn't let a click meant for the last question answer the next one", async () => {
    ui();
    await settle();
    act(() => useFolderQuestion.setState({ question: { ...question, id: "q2" } }));
    expect(button("Allow").disabled).toBe(true);
    fireEvent.click(button("Allow"));
    expect(mocks.invoke).not.toHaveBeenCalled();
    await settle();
    expect(button("Allow").disabled).toBe(false);
  });

  it("shows why an answer didn't count", async () => {
    mocks.invoke.mockImplementation(async (name: string) => {
      if (name === "agent_folder_answer") throw "That folder was moved.";
      return null;
    });
    ui();
    await settle();
    fireEvent.click(button("Allow"));
    await settle();
    expect(screen.getByText("That folder was moved.")).toBeTruthy();
  });
});
