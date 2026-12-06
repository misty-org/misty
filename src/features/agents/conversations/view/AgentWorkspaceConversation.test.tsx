import "@/tests/ports/spaces";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";
import type { AgentProfile } from "@/shared/schemas";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import type * as ActionQuestions from "@/features/agents/island/action_questions";
import type * as LocalExecutionState from "@/features/agents/runs/local-execution/local_execution_state";
import { NoticeViewport } from "@misty/ui";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { AgentWorkspaceConversation } from "./AgentWorkspaceConversation";
vi.mock("./AgentConversationView", () => ({
  AgentConversationView: () => <div>Conversation messages</div>,
}));
const finishExecutionMock = vi.fn(async () => {});
vi.mock("@/features/agents/runs/local-execution/local_execution_state", async (importOriginal) => ({
  ...(await importOriginal<typeof LocalExecutionState>()),
  finishLocalExecution: () => finishExecutionMock(),
}));
vi.mock("@/shared/platform/tauri", () => import("@/tests/mocks/tauri_host"));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => undefined) }));
vi.mock("@/features/agents/island/action_questions", async (importOriginal) => ({
  ...(await importOriginal<typeof ActionQuestions>()),
  listenForActionQuestions: () => undefined,
}));
const submit = vi.fn(async (..._args: unknown[]) => {});
const agent = {
  id: "writer",
  name: "Writing partner",
  role: "Help me write",
  enabled: true,
  avatar: {},
} as AgentProfile;
const renderWorkspace = (profile = agent) =>
  render(
    <MemoryRouter>
      <AgentWorkspaceConversation
        agent={profile}
        spaceId="studio"
        accountId="owner"
        onCreate={() => {}}
      />
      <NoticeViewport />
    </MemoryRouter>,
  );
beforeEach(() => {
  vi.clearAllMocks();
  useMistyStore.setState({
    accountId: "owner",
    selectedAgentId: "another-agent",
    selectedSpaceId: "another-space",
    activeConversationId: "",
    conversations: [],
    working: false,
    error: null,
    loadConversations: async () => {},
    submitAnswer: submit,
    executionMode: "user",
  });
  Object.defineProperty(window.navigator, "platform", {
    value: "MacIntel",
    configurable: true,
  });
});
afterEach(cleanup);
describe("Agents workspace conversations", () => {
  it("submits to the displayed agent without binding its conversation to a Space", async () => {
    renderWorkspace();
    fireEvent.change(screen.getByLabelText("Message"), {
      target: {
        value: "Draft a launch note",
      },
    });
    fireEvent.click(
      screen.getByRole("button", {
        name: "Send message",
      }),
    );
    await waitFor(() => expect(submit).toHaveBeenCalledOnce());
    expect(useMistyStore.getState()).toMatchObject({
      selectedAgentId: "writer",
      selectedSpaceId: "",
    });
    expect(submit).toHaveBeenCalledWith(
      "Draft a launch note",
      [],
      undefined,
      [],
      {
        conversationId: "",
        context: [],
      },
      {
        executionMode: "user",
      },
    );
    expect((screen.getByLabelText("Message") as HTMLTextAreaElement).value).toBe("");
  });
  it("keeps a failed draft available to retry", async () => {
    submit.mockImplementationOnce(async () => {
      useMistyStore.setState({
        error: "Connection interrupted",
      });
    });
    renderWorkspace();
    fireEvent.change(screen.getByLabelText("Message"), {
      target: {
        value: "Keep this draft",
      },
    });
    fireEvent.click(
      screen.getByRole("button", {
        name: "Send message",
      }),
    );
    await waitFor(() =>
      expect(screen.getByRole("alert").textContent).toContain("Connection interrupted"),
    );
    expect((screen.getByLabelText("Message") as HTMLTextAreaElement).value).toBe("Keep this draft");
  });
  it("leaves the empty conversation focused on the composer", () => {
    renderWorkspace();
    expect(screen.queryByRole("heading")).toBeNull();
    expect(screen.queryByRole("switch", { name: "Ask before taking control" })).toBeNull();
    expect(screen.getByLabelText("Message")).toBeTruthy();
    expect(submit).not.toHaveBeenCalled();
  });
  it("does not send to a disabled agent", () => {
    renderWorkspace({
      ...agent,
      enabled: false,
    });
    fireEvent.change(screen.getByLabelText("Message"), {
      target: {
        value: "Hello",
      },
    });
    fireEvent.keyDown(screen.getByLabelText("Message"), {
      key: "Enter",
    });
    expect(submit).not.toHaveBeenCalled();
    expect(
      (
        screen.getByRole("button", {
          name: "Send message",
        }) as HTMLButtonElement
      ).disabled,
    ).toBe(true);
  });
});

it("sends follow-ups to the scheduled conversation even when another chat is globally active", async () => {
  useMistyStore.setState({
    activeConversationId: "other-chat",
    conversations: ["scheduled-chat", "other-chat"].map((id) => ({
      id,
      agentId: agent.id,
      title: id,
      messages: [],
      remote: false,
      createdAt: "",
      updatedAt: "",
      spaceId: "",
    })),
  });
  render(
    <MemoryRouter>
      <AgentWorkspaceConversation
        agent={agent}
        conversationId="scheduled-chat"
        accountId="owner"
        spaceId=""
        onCreate={() => {}}
      />
    </MemoryRouter>,
  );
  fireEvent.change(screen.getByLabelText("Message"), {
    target: { value: "Expand on the last run" },
  });
  fireEvent.click(screen.getByRole("button", { name: "Send message" }));
  await waitFor(() => expect(submit).toHaveBeenCalledOnce());
  expect(submit.mock.calls[0][4]).toEqual({ conversationId: "scheduled-chat", context: [] });
});
