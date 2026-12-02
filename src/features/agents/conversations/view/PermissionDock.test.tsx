import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const m = vi.hoisted(() => ({ invoke: vi.fn(), remember: vi.fn(), shown: true }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: m.invoke }));
vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: vi.fn(), UserAttentionType: {} }));
vi.mock("@/features/agents/grants/local_site_grants", () => ({ rememberSiteGrant: m.remember }));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => false }));
vi.mock("@/features/agents/personal/agent_account", () => ({
  startTellingNativeTheAccount: vi.fn(),
}));
vi.mock("@/features/app-windows", () => ({ useWorkspaceViewShown: () => m.shown }));

import { NoticeViewport } from "@misty/ui";
import { PermissionDock } from "./PermissionDock";
import {
  useActionQuestions,
  useDockedQuestionAgents,
  type ActionQuestion,
} from "@/features/agents/island/action_questions";

const question = (extra: Partial<ActionQuestion> = {}): ActionQuestion => ({
  id: "q1",
  kind: "action",
  control: "Bash: npm publish",
  reason: "",
  site: "",
  agentId: "a1",
  taskId: "t",
  ...extra,
});

const view = (agentId = "a1") =>
  render(
    <>
      <PermissionDock agentId={agentId} />
      <NoticeViewport />
    </>,
  );

beforeEach(() => {
  m.shown = true;
  m.invoke.mockReset().mockResolvedValue(undefined);
  m.remember.mockReset().mockResolvedValue(undefined);
  useActionQuestions.setState({ items: [] });
  useDockedQuestionAgents.setState({ counts: {} });
});
afterEach(cleanup);

describe("PermissionDock", () => {
  it("shows nothing without a question for this agent", () => {
    useActionQuestions.setState({ items: [question({ agentId: "other" })] });
    const { container } = view();
    expect(container.textContent).toBe("");
  });

  it("docks the agent's question, says what it would do, and allows it once", async () => {
    useActionQuestions.setState({
      items: [question(), question({ id: "q2", control: "Write: a.ts" })],
    });
    view();
    expect(useDockedQuestionAgents.getState().counts.a1).toBe(1);
    expect(screen.getByText("Permission required")).toBeTruthy();
    expect(screen.getByText("Run a command")).toBeTruthy();
    expect(screen.getByText("npm publish")).toBeTruthy();
    expect(screen.getByText("Bash, 1 of 2")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Allow once" }));
    await vi.waitFor(() =>
      expect(m.invoke).toHaveBeenCalledWith("agent_action_confirm", { id: "q1", allow: true }),
    );
    expect(await screen.findByText("Edit files")).toBeTruthy();
  });

  it.each([
    ["Read: notes.md", "Read a file"],
    ["web_search: llamas", "Search the web"],
    ["fetch_url: https://x.test", "Open a web page"],
    ["Mystery", "Use Mystery"],
  ])("summarises %s as %s", (control, summary) => {
    useActionQuestions.setState({ items: [question({ control })] });
    view();
    expect(screen.getByText(summary)).toBeTruthy();
  });

  it("asks about a site step with its reason and can always allow it", async () => {
    useActionQuestions.setState({
      items: [
        question({
          kind: "send",
          control: "Send to ana@example.com",
          reason: "The agent wants to email the report.",
          site: "mail.example.com",
          origin: "https://mail.example.com",
          rememberable: true,
        }),
      ],
    });
    view();
    expect(screen.getByText("Send messages on mail.example.com")).toBeTruthy();
    expect(screen.getByText("The agent wants to email the report.")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Always allow" }));
    await vi.waitFor(() =>
      expect(m.remember).toHaveBeenCalledWith({
        agentId: "a1",
        kind: "send",
        origin: "https://mail.example.com",
      }),
    );
    expect(m.invoke).toHaveBeenCalledWith("agent_action_confirm", { id: "q1", allow: true });
  });

  it("answers from the keyboard", async () => {
    useActionQuestions.setState({
      items: [
        question({ origin: "https://a.test", rememberable: true }),
        question({ id: "q2" }),
        question({ id: "q3" }),
      ],
    });
    view();
    fireEvent.keyDown(window, { key: "Enter", altKey: true, shiftKey: true });
    await vi.waitFor(() => expect(m.remember).toHaveBeenCalled());
    await vi.waitFor(() => expect(useActionQuestions.getState().items).toHaveLength(2));
    await act(async () => undefined);
    fireEvent.keyDown(window, { key: "Backspace", altKey: true });
    await vi.waitFor(() =>
      expect(m.invoke).toHaveBeenCalledWith("agent_action_confirm", { id: "q2", allow: false }),
    );
    await vi.waitFor(() => expect(useActionQuestions.getState().items).toHaveLength(1));
    await act(async () => undefined);
    fireEvent.keyDown(window, { key: "Enter", altKey: true });
    await vi.waitFor(() =>
      expect(m.invoke).toHaveBeenCalledWith("agent_action_confirm", { id: "q3", allow: true }),
    );
    fireEvent.keyDown(window, { key: "Enter" });
    expect(m.invoke).toHaveBeenCalledTimes(3);
  });

  it("says nothing was done when the answer can't be sent", async () => {
    m.invoke.mockRejectedValue(new Error("closed"));
    useActionQuestions.setState({ items: [question()] });
    view();
    fireEvent.click(screen.getByRole("button", { name: "Deny" }));
    expect(await screen.findByText("That question already closed. Nothing was done.")).toBeTruthy();
  });

  it("stays hidden while its view isn't shown", () => {
    m.shown = false;
    useActionQuestions.setState({ items: [question()] });
    const { container } = view();
    expect(container.textContent).toBe("");
    expect(useDockedQuestionAgents.getState().counts.a1).toBeUndefined();
  });
});
