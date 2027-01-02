import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { NoticeViewport, TooltipProvider } from "@misty-ui/desktop";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));

vi.mock("@shared/platform/nativeInvoke", () => ({ invoke: mocks.invoke }));
vi.mock("@shared/lib/liveAgentsPort", () => ({ liveAgentName: () => "Atlas" }));

const { useFolderQuestion } = await import("./folderQuestions");
const { AgentControlQuestions } = await import("./AgentControlQuestions");
// They load when there is something to ask; loaded here so the fake clock needn't wait for them.
await Promise.all([import("./AgentActionQuestions"), import("./AgentFolderQuestion")]);

beforeEach(() => {
  vi.useFakeTimers();
  mocks.invoke.mockReset();
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

it("still says why an answer didn't count once the question is gone", async () => {
  mocks.invoke.mockImplementation(async (name: string) => {
    if (name === "agent_folder_answer") throw "That folder was moved.";
    return null;
  });
  useFolderQuestion.setState({
    question: {
      id: "q1",
      agentId: "a1",
      place: "Documents › Budget",
      path: "/Users/ana/Documents/Budget",
      change: false,
      once: true,
    },
  });
  render(
    <TooltipProvider>
      <AgentControlQuestions ofBot={() => null} />
      <NoticeViewport />
    </TooltipProvider>,
  );
  const settle = () => act(async () => void (await vi.advanceTimersByTimeAsync(600)));
  // The card loads first, and takes clicks only after it has been on screen for a moment.
  await settle();
  await settle();
  fireEvent.click(screen.getByRole("button", { name: "Allow" }));
  await settle();
  expect(screen.queryByText(/wants to read/)).toBeNull();
  expect(screen.getByText("That folder was moved.")).toBeTruthy();
});
