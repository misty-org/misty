import { beforeEach, expect, it, vi } from "vitest";
import type { ScreenRequest } from "@/features/agents/runs/invocations/invocation_types";
import type { MistyState } from "@/features/agents/conversations/state/misty_state";
const mocks = vi.hoisted(() => ({
  capture: vi.fn(async () => ({ capture: { id: "shot" }, label: "Window" })),
  desktop: true,
  companion: {
    accountId: "",
    submit: undefined as undefined | ((request: unknown) => Promise<void>),
  },
}));
vi.mock("./screen_context", () => ({ captureMistyScreen: mocks.capture }));
vi.mock("@/features/agents/runs/jobs/workspace_autopilot", () => ({
  visibleAutopilotAvailable: () => mocks.desktop,
}));
vi.mock("@/features/agents/tutor/cursor/companion_state", () => ({
  useCompanionState: { getState: () => mocks.companion },
}));
import {
  continueAfterScreenRequest,
  declineScreenRequest,
  openScreenAndContinue,
} from "./screen_requests";

let state: MistyState;
const get = () => state;
const set = (patch: Partial<MistyState> | ((s: MistyState) => Partial<MistyState>)) => {
  state = { ...state, ...(typeof patch === "function" ? patch(state) : patch) };
};
const submitAnswer = vi.fn(async (..._args: unknown[]) => {});
function withRequest(request: ScreenRequest) {
  state = {
    accountId: "owner",
    working: false,
    error: null,
    submitAnswer,
    conversations: [
      {
        id: "chat",
        title: "Chat",
        createdAt: "",
        updatedAt: "",
        messages: [
          {
            id: "reply",
            role: "assistant",
            mode: "ask",
            content: "",
            createdAt: "",
            screenRequest: request,
          },
        ],
      },
    ],
  } as unknown as MistyState;
}
const current = () => state.conversations[0].messages[0].screenRequest;
beforeEach(() => {
  submitAnswer.mockClear();
  mocks.capture.mockClear();
  mocks.companion = { accountId: "", submit: undefined };
});

it("follows the place the user named", async () => {
  withRequest({
    kind: "open",
    reason: "Open Gmail in a new tab",
    location: "window",
    chosen: true,
    url: "https://mail.google.com",
    state: "pending",
  });
  continueAfterScreenRequest(set, get, "chat", "reply");
  await vi.waitFor(() => expect(submitAnswer).toHaveBeenCalled());
  expect(submitAnswer.mock.calls[0][5]).toMatchObject({ openScreen: true });
});

it("opens a new tab in this window at the requested page", async () => {
  withRequest({
    kind: "open",
    reason: "Read the site",
    location: "window",
    url: "https://example.com",
    state: "pending",
  });
  continueAfterScreenRequest(set, get, "chat", "reply");
  await vi.waitFor(() => expect(current()?.state).toBe("opened"));
  expect(submitAnswer).toHaveBeenCalledWith(
    expect.stringContaining("new browser tab"),
    [],
    undefined,
    [],
    { conversationId: "chat", context: [] },
    expect.objectContaining({ executionMode: "agent", continuation: true, openScreen: true }),
  );
  expect(submitAnswer.mock.calls[0][0]).toContain("Start at https://example.com.");
});

it("starts desktop control with Misty's own cursor, whatever the screen location", async () => {
  withRequest({
    kind: "desktop",
    reason: "Add a row in Numbers",
    location: "ask",
    state: "pending",
  });
  continueAfterScreenRequest(set, get, "chat", "reply");
  await vi.waitFor(() => expect(current()?.state).toBe("opened"));
  expect(submitAnswer.mock.calls[0][0]).toContain("desktop apps with its own cursor");
  expect(submitAnswer.mock.calls[0][5]).toMatchObject({
    executionMode: "agent",
    continuation: true,
    openScreen: false,
  });
  mocks.desktop = false;
  withRequest({
    kind: "desktop",
    reason: "Add a row in Numbers",
    location: "window",
    state: "pending",
  });
  continueAfterScreenRequest(set, get, "chat", "reply");
  await vi.waitFor(() => expect(current()?.state).toBe("failed"));
  expect(current()?.error).toContain("needs the Misty app on macOS or Windows");
  mocks.desktop = true;
});

it("waits for the user's choice when the account asks each time", async () => {
  withRequest({ kind: "open", reason: "Read the site", location: "ask", state: "pending" });
  continueAfterScreenRequest(set, get, "chat", "reply");
  expect(submitAnswer).not.toHaveBeenCalled();
  expect(current()?.state).toBe("pending");
  await openScreenAndContinue(set, get, "chat", "reply");
  expect(submitAnswer.mock.calls[0][5]).toMatchObject({ executionMode: "agent" });
  withRequest({ kind: "open", reason: "Read the site", location: "ask", state: "pending" });
  declineScreenRequest(set, get, "chat", "reply");
  expect(current()?.state).toBe("declined");
});

it("looks through the companion when it runs, so the answer can point at the screen", async () => {
  const submit = vi.fn(async () => {});
  mocks.companion = { accountId: "owner", submit };
  withRequest({ kind: "look", reason: "See the error", location: "ask", state: "pending" });
  continueAfterScreenRequest(set, get, "chat", "reply");
  await vi.waitFor(() => expect(current()?.state).toBe("opened"));
  expect(submit).toHaveBeenCalledWith(
    expect.objectContaining({ conversationId: "chat", look: true, continuation: true }),
  );
  expect(submitAnswer).not.toHaveBeenCalled();
});

it("attaches a window capture when the companion is not running", async () => {
  withRequest({ kind: "look", reason: "See the error", location: "window", state: "pending" });
  continueAfterScreenRequest(set, get, "chat", "reply");
  await vi.waitFor(() => expect(current()?.state).toBe("opened"));
  expect(mocks.capture).toHaveBeenCalledOnce();
  expect(submitAnswer.mock.calls[0][5]).toMatchObject({
    executionMode: "user",
    capture: { id: "shot" },
  });
});

it("reports a failure on the card instead of starting work while another task runs", async () => {
  withRequest({ kind: "open", reason: "Read the site", location: "window", state: "pending" });
  state = { ...state, working: true };
  await openScreenAndContinue(set, get, "chat", "reply");
  expect(current()).toMatchObject({
    state: "failed",
    error: expect.stringContaining("Another task"),
  });
  expect(submitAnswer).not.toHaveBeenCalled();
});
