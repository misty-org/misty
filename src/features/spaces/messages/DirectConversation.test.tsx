import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import { DirectConversation } from "./DirectConversation";
import { pruneDirectDrafts } from "./use_direct_draft";
import type { Direct } from "./social_api";

const api = vi.hoisted(() => ({ messages: vi.fn(), send: vi.fn() }));
vi.mock("@/features/spaces/chat/components/ChatAvatar", () => ({ ChatAvatar: () => null }));
vi.mock("@/features/spaces/members/member_pictures", () => ({ useMemberPicture: () => null }));
vi.mock("@/features/spaces/api/protected_download", () => ({ downloadProtectedFile: vi.fn() }));
vi.mock("./DirectOptions", () => ({ PickAttachment: () => null, ConversationMembers: () => null }));
vi.mock("./social_api", () => ({
  socialAPI: api,
  directName: (dm: Direct) => dm.title,
  mergeMessages: (_before: unknown[], after: unknown[]) => after,
}));
vi.mock("./social_directory", () => ({ useDirectory: () => 0, refreshDirectory: vi.fn() }));

function show(kind: Direct["kind"] = "direct", id = "dm", me = "me") {
  const dm = { kind, id, members: [], title: "Design", last_seq: 0, read_seq: 0 };
  return render(
    <TooltipProvider>
      <DirectConversation dm={dm} me={me} people={[]} focused close={vi.fn()} />
    </TooltipProvider>,
  );
}

afterEach(() => {
  cleanup();
  pruneDirectDrafts();
  vi.resetAllMocks();
});

it.each(["direct", "group"] as const)(
  "restores a %s draft only in its original account and conversation",
  async (kind) => {
    api.messages.mockResolvedValue({ messages: [] });
    const first = show(kind);
    await screen.findByText("This is the start of the conversation.");
    fireEvent.change(screen.getByLabelText("Message Design"), {
      target: { value: "Private draft" },
    });
    first.unmount();
    const other = show(kind, "another");
    expect(screen.queryByDisplayValue("Private draft")).toBeNull();
    other.unmount();
    const switched = show(kind, "dm", "other");
    expect(screen.queryByDisplayValue("Private draft")).toBeNull();
    switched.unmount();
    show(kind);
    expect(screen.getByDisplayValue("Private draft")).toBeTruthy();
    expect(api.send).not.toHaveBeenCalled();
  },
);

it("keeps unconfirmed messages and reuses their original nonce after closing a group", async () => {
  api.messages.mockResolvedValue({ messages: [] });
  api.send.mockRejectedValueOnce(new Error("offline")).mockResolvedValueOnce({
    id: "reply",
    seq: 0,
    sender_user_id: "me",
    body: "Retry me",
    created_at: "2026-12-11T00:00:00Z",
  });
  const first = show("group");
  await screen.findByText("This is the start of the conversation.");
  const draft = screen.getByLabelText("Message Design");
  fireEvent.change(draft, { target: { value: "Retry me" } });
  fireEvent.keyDown(draft, { key: "Enter", shiftKey: true });
  fireEvent.keyDown(draft, { key: "Enter", isComposing: true });
  expect(api.send).not.toHaveBeenCalled();
  fireEvent.keyDown(draft, { key: "Enter" });
  await screen.findByText("Send unconfirmed. Retry to check delivery.");
  first.unmount();
  show("group");
  await screen.findByText("This is the start of the conversation.");
  expect(api.send).toHaveBeenCalledOnce();
  fireEvent.click(screen.getByRole("button", { name: "Retry send" }));
  await waitFor(() => expect(screen.queryByDisplayValue("Retry me")).toBeNull());
  expect(api.send).toHaveBeenCalledTimes(2);
  expect(api.send.mock.calls[1]).toEqual(api.send.mock.calls[0]);
  expect(api.send.mock.calls[0]![1].client_nonce).toBeTruthy();
  expect(screen.getByText("Retry me")).toBeTruthy();
});

it.each(["direct", "group"] as const)(
  "keeps %s history and the draft when toggling empty search",
  async (kind) => {
    api.messages.mockResolvedValue({ messages: [] });
    show(kind);
    await screen.findByText("This is the start of the conversation.");
    const toggle = screen.getByRole("button", { name: "Search messages" });
    fireEvent.change(screen.getByLabelText("Message Design"), { target: { value: "Draft" } });
    fireEvent.click(toggle);
    const field = screen.getByLabelText("Search in conversation");
    expect(document.activeElement).toBe(field);
    expect(screen.getByText("This is the start of the conversation.")).toBeTruthy();
    fireEvent.keyDown(field, { key: "Escape" });
    expect(document.activeElement).toBe(toggle);
    expect(screen.getByDisplayValue("Draft")).toBeTruthy();
    expect(screen.getByText("This is the start of the conversation.")).toBeTruthy();
    expect(api.messages).toHaveBeenCalledOnce();
    expect(api.send).not.toHaveBeenCalled();
  },
);

it("clears the query before Escape exits the search", async () => {
  api.messages.mockResolvedValue({ messages: [] });
  show();
  await screen.findByText("This is the start of the conversation.");
  fireEvent.click(screen.getByRole("button", { name: "Search messages" }));
  const field = screen.getByLabelText("Search in conversation");
  fireEvent.change(field, { target: { value: "notes" } });
  await screen.findByText("No matching messages");
  fireEvent.keyDown(field, { key: "Escape" });
  expect(screen.getByLabelText("Search in conversation")).toBeTruthy();
  await screen.findByText("This is the start of the conversation.");
  fireEvent.keyDown(field, { key: "Escape" });
  expect(screen.queryByLabelText("Search in conversation")).toBeNull();
});

it("keeps Enter from submitting during loading or after losing read access", async () => {
  api.messages.mockRejectedValue(new Error("Read denied"));
  show();
  const field = screen.getByLabelText("Message Design");
  fireEvent.change(field, { target: { value: "Draft" } });
  fireEvent.keyDown(field, { key: "Enter" });
  await waitFor(() => expect(screen.getByText("Couldn’t open this conversation.")).toBeTruthy());
  fireEvent.keyDown(field, { key: "Enter" });
  expect(api.send).not.toHaveBeenCalled();
  expect(screen.getByDisplayValue("Draft")).toBeTruthy();
});

it.each(["direct", "group"] as const)(
  "adds a quoted %s reply to the existing draft without sending, with cancellation and retry",
  async (kind) => {
    const post = {
      id: "first",
      seq: 0,
      created_at: "2026-12-11T00:00:00Z",
      body: "The original\nthread",
      sender_user_id: "Pat",
    };
    api.messages.mockResolvedValue({ messages: [post] });
    api.send.mockRejectedValue(new Error("offline"));
    const first = show(kind);
    await screen.findByText(/original/);
    const box = screen.getByLabelText("Message Design");
    fireEvent.change(box, { target: { value: "My answer" } });
    fireEvent.click(screen.getByRole("button", { name: "Quote reply" }));
    expect(screen.getByText("Quoting")).toBeTruthy();
    expect(screen.getByDisplayValue("My answer")).toBeTruthy();
    fireEvent.keyDown(box, { key: "Escape" });
    expect(screen.queryByText("Quoting")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Quote reply" }));
    first.unmount();
    show(kind);
    await screen.findByText("Quoting");
    expect(api.send).not.toHaveBeenCalled();
    fireEvent.keyDown(screen.getByDisplayValue("My answer"), { key: "Enter", repeat: true });
    expect(api.send).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Send" }));
    await screen.findByText("Send unconfirmed. Retry to check delivery.");
    expect(api.send).toHaveBeenCalledExactlyOnceWith(
      "dm",
      expect.objectContaining({ body: "> Former member — The original thread\n\nMy answer" }),
    );
    fireEvent.click(screen.getByRole("button", { name: "Cancel reply" }));
    expect(screen.queryByText("Quoting")).toBeNull();
    expect(screen.getByDisplayValue("My answer")).toBeTruthy();
  },
);

it("blocks an oversized DM including the quoted text, and counts emoji as one character", async () => {
  api.messages.mockResolvedValue({
    messages: [
      {
        id: "first",
        seq: 0,
        created_at: "2026-12-11T00:00:00Z",
        body: "Note",
        sender_user_id: "Pat",
      },
    ],
  });
  show();
  await screen.findByText("Note");
  const box = screen.getByLabelText("Message Design");
  fireEvent.change(box, { target: { value: "😊".repeat(8000) } });
  expect(screen.queryByText(/Shorten your message/)).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Quote reply" }));
  expect(screen.getByText(/Shorten your message/).getAttribute("role")).toBe("alert");
  fireEvent.keyDown(box, { key: "Enter" });
  expect(api.send).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Cancel reply" }));
  expect(screen.queryByText(/Shorten your message/)).toBeNull();
});
