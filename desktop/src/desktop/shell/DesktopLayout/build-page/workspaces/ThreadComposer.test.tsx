import { useRef, useState } from "react";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty-ui/desktop";

vi.mock("@/features/agents", async () => ({
  ...(await import("@/features/agents/conversations/composer/MistyComposer")),
  DraftDictation: () => null,
}));
vi.mock("@/features/agents/composerControls", async () => ({
  ...(await import("@/features/agents/conversations/composer/voiceNote")),
  ...(await import("@/features/agents/conversations/view/engine/HiddenQuestionBar")),
  localDocuments: { available: () => false },
  useAgentAccountId: () => "me",
  ComposerUsage: ({ engine }: { engine?: string }) => <p>{`Usage of ${engine}`}</p>,
}));

const { ThreadComposer } = await import("./ThreadComposer");

const submit = vi.fn();
const stop = vi.fn();
function Box({
  text = "Look again",
  working = false,
  stopping = false,
  stops = true,
}: {
  text?: string;
  working?: boolean;
  stopping?: boolean;
  stops?: boolean;
}) {
  const [draft, setDraft] = useState(text);
  const field = useRef<HTMLTextAreaElement | null>(null);
  return (
    <TooltipProvider>
      <ThreadComposer
        value={draft}
        setDraft={setDraft}
        textareaRef={field}
        onSubmit={submit}
        working={working}
        stopping={stopping}
        onStop={stops ? stop : undefined}
        usage={{ conversationId: "c", engine: "codex" }}
        placeholder="Message Scout"
      />
    </TooltipProvider>
  );
}
afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

it("sends while nothing runs, and offers nothing to stop", () => {
  render(<Box />);
  expect(screen.getByPlaceholderText("Message Scout")).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Stop run" })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Send message" }));
  expect(submit).toHaveBeenCalledOnce();
});

it("shows what the chat used, whatever the chat is with", () => {
  render(<Box />);
  expect(screen.getByText("Usage of codex")).toBeTruthy();
});

it("queues what was typed while the agent works, and never offers to steer it", () => {
  render(<Box working />);
  fireEvent.click(screen.getByRole("button", { name: "Queue" }));
  expect(submit).toHaveBeenCalledOnce();
  expect(screen.queryByRole("button", { name: "Steer message" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Stop run" })).toBeNull();
});

it("has Stop in the place of Send while the box is empty", () => {
  const { rerender } = render(<Box text="" working />);
  fireEvent.click(screen.getByRole("button", { name: "Stop run" }));
  expect(stop).toHaveBeenCalledOnce();
  expect(screen.queryByRole("button", { name: "Queue" })).toBeNull();
  rerender(<Box text="" working stopping />);
  expect(screen.getByRole("button", { name: "Stopping" })).toHaveProperty("disabled", true);
});

it("has no Stop where the box can't stop what runs", () => {
  render(<Box text="" working stops={false} />);
  expect(screen.queryByRole("button", { name: "Stop run" })).toBeNull();
});
