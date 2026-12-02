import {
  composer,
  conversation,
  fixture,
  openAgentSettings,
  openChat,
  renderAgentsPage,
  typeDraft,
} from "./AgentsPage.testFixtures";
import { act, fireEvent, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, it } from "vitest";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";
import { useRailShown } from "@/features/agents/context-panel/rail_layout_store";
import { provideReactionPicker } from "@/shared/lib/reaction_picker";

beforeEach(() => useRailShown.setState({ value: true }));

it("edits a global agent without requiring a work Space", async () => {
  renderAgentsPage();
  openAgentSettings();
  await waitFor(() => expect(screen.getByLabelText("Name")).toBeTruthy());
  fireEvent.change(screen.getByLabelText("Name"), { target: { value: "Launch coordinator" } });
  expect(screen.queryByLabelText("Agent work Space")).toBeNull();
  expect((screen.getByLabelText("Name") as HTMLInputElement).value).toBe("Launch coordinator");
});

it("continues the open chat and starts new work", async () => {
  useMistyStore.setState({
    conversations: [
      { ...conversation("draft", "Launch draft"), spaceId: "home", personalSpace: true },
      { ...conversation("private", "Other draft"), spaceId: "home", personalSpace: true },
      { ...conversation("shared", "Team draft"), spaceId: "team" },
    ],
  });
  useMistyStore.setState({ activeConversationId: "private" });
  renderAgentsPage();
  typeDraft("Continue this conversation");
  await act(async () => {
    fireEvent.click(screen.getByRole("button", { name: "Send message" }));
  });
  await waitFor(() => expect(fixture.submit).toHaveBeenCalledOnce());
  expect(fixture.submit).toHaveBeenLastCalledWith(
    "Continue this conversation",
    [],
    undefined,
    [],
    expect.objectContaining({ conversationId: "private" }),
    { executionMode: "user", interactionMode: "auto" },
  );
  await waitFor(() => expect(composer().value).toBe(""));
  fireEvent.click(screen.getByRole("button", { name: "New task" }));
  typeDraft("Start personal work");
  await act(async () => {
    fireEvent.click(screen.getByRole("button", { name: "Send message" }));
  });
  await waitFor(() => expect(fixture.submit).toHaveBeenCalledTimes(2));
  expect(fixture.submit).toHaveBeenLastCalledWith(
    "Start personal work",
    [],
    undefined,
    [],
    { conversationId: "", context: [] },
    { executionMode: "user", interactionMode: "auto" },
  );
  expect(useMistyStore.getState().selectedSpaceId).toBe("");
});

it("preserves an unsent message until a new task is explicitly confirmed", () => {
  renderAgentsPage();
  typeDraft("Keep this message");
  fireEvent.click(screen.getByRole("button", { name: "New task" }));
  expect(screen.getByRole("alertdialog")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Keep editing" }));
  expect(composer().value).toBe("Keep this message");
  fireEvent.click(screen.getByRole("button", { name: "New task" }));
  fireEvent.click(screen.getByRole("button", { name: "Discard and switch" }));
  expect(composer().value).toBe("");
});

it("saves an emoji avatar while preserving unrelated avatar metadata", async () => {
  provideReactionPicker(({ anchor, open, onSelect }) => (
    <span>
      {anchor}
      {open ? (
        <button type="button" onClick={() => onSelect("🦊")}>
          Pick fox
        </button>
      ) : null}
    </span>
  ));
  fixture.agent.avatar = { kind: "persona", persona: "writer", emoji: "✏️", custom: "preserved" };
  renderAgentsPage();
  openAgentSettings();
  await waitFor(() => expect(screen.getByLabelText("Name")).toBeTruthy());
  fireEvent.click(screen.getByRole("button", { name: "Change face" }));
  fireEvent.click(screen.getByRole("button", { name: "Pick fox" }));
  fireEvent.click(screen.getByRole("button", { name: "Save changes" }));
  await waitFor(() =>
    expect(fixture.save).toHaveBeenCalledWith(
      expect.objectContaining({
        avatar: { emoji: "🦊", custom: "preserved" },
      }),
      "communications",
    ),
  );
});

it("names the agent it chats with, with nothing to switch", () => {
  fixture.includeSecond = true;
  renderAgentsPage();
  expect(screen.getAllByRole("heading", { name: "Communications" }).length).toBeGreaterThan(0);
  openChat("research");
  expect(screen.getAllByRole("heading", { name: /^Research/ }).length).toBeGreaterThan(0);
  expect(screen.queryByRole("button", { name: /^Switch agent/ })).toBeNull();
  expect(useMistyStore.getState().selectedAgentId).toBe("research");
});
