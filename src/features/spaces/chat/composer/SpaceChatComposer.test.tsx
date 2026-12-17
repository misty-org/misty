import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { TooltipProvider } from "@misty/ui";
import type { FormEvent } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { SpaceMember, SpaceMessage } from "@/features/spaces/api/dto/entities";

const api = vi.hoisted(() => ({
  session: 0,
  uploadLibraryPath: vi.fn(),
  uploadLibraryBlob: vi.fn(),
  discardUnsentAttachment: vi.fn(async () => undefined),
}));

vi.mock("@/features/spaces/api/api", async (original) => ({
  ...(await original<object>()),
  spacesAPI: api,
}));
vi.mock("@/api/client/session", async (original) => ({
  ...(await original<object>()),
  readAPISessionGeneration: () => api.session,
}));
vi.mock("@/features/spaces/chat/emoji/ChatEmojiPicker", () => ({
  ChatEmojiPicker: (props: { children: unknown; onSelect(emoji: string): void }) => (
    <>
      {props.children as never}
      <button type="button" onClick={() => props.onSelect("🎉")}>
        Pick party
      </button>
    </>
  ),
}));
vi.mock("./SpaceChatPicker", () => ({
  SpaceChatPicker: (props: {
    source: string;
    pendingAttachmentCount: number;
    onClose(): void;
    onChooseFiles(paths: string[]): void;
    onChooseArtifacts(artifacts: unknown[]): void;
  }) => (
    <div role="dialog" aria-label={`Pick from ${props.source}`}>
      <span>{`${props.pendingAttachmentCount} waiting`}</span>
      <button type="button" onClick={() => props.onChooseFiles(["/home/notes.txt"])}>
        Choose notes
      </button>
      <button
        type="button"
        onClick={() =>
          props.onChooseArtifacts([
            { id: "art-1", name: "Launch plan", mime: "text/plain", size: 3, current_version: 1 },
          ])
        }
      >
        Choose plan
      </button>
      <button type="button" onClick={props.onClose}>
        Close picker
      </button>
    </div>
  ),
}));

import { useChatSuggestions } from "@/features/spaces/chat/hooks/use_chat_suggestions";
import { useComposerInput } from "@/features/spaces/chat/hooks/use_composer_input";
import { SpaceChatComposer } from "./SpaceChatComposer";
import { useSpaceChatDraft, type SpaceChatDraft } from "./use_space_chat_draft";

const members = [
  { user_id: "me", name: "Me", email: "me@example.com" },
  { user_id: "ana", name: "Ana", email: "ana@example.com" },
  { user_id: "bo", name: "Bo", email: "bo@example.com" },
] as SpaceMember[];

const messages: SpaceMessage[] = [
  {
    seq: 1,
    id: "m1",
    space_id: "space-1",
    sender_user_id: "ana",
    sender_name: "Ana",
    sender_kind: "person",
    content: [{ type: "text", text: "Hi" }],
    created_at: "2026-11-01T00:00:00Z",
  },
];

type Options = {
  canWrite?: boolean;
  isConversation?: boolean;
  pickerOpen?: boolean;
  typingLabel?: string;
  onEditLast?: () => void;
};

const seen = { draft: null as SpaceChatDraft | null };

function Harness(
  props: Options & {
    onSubmit(event: FormEvent): void;
    onOpenPicker(source: string): void;
    onClosePicker(): void;
    stop(): void;
    onTextInput(value: string): void;
  },
) {
  const draft = useSpaceChatDraft("space-1", "conversation-1");
  seen.draft = draft;
  const suggestions = useChatSuggestions({
    spaceId: "space-1",
    members,
    currentUserId: "me",
    roles: [{ id: "r1", name: "Mods", color: "#ff0000" }],
    agents: [{ agent_id: "ag1", agent_name: "Scout" }] as never,
  });
  const canWrite = props.canWrite ?? true;
  const input = useComposerInput({
    draft,
    suggestions,
    canWriteMessages: canWrite,
    canUploadAttachments: canWrite,
    openPicker: props.onOpenPicker,
  });
  return (
    <SpaceChatComposer
      spaceId="space-1"
      canWrite={canWrite}
      isConversation={props.isConversation ?? true}
      draft={draft}
      suggestions={suggestions}
      input={input}
      typing={
        {
          label: props.typingLabel ?? "",
          stop: props.stop,
          onTextInput: props.onTextInput,
        } as never
      }
      messages={messages}
      pickerOpen={props.pickerOpen ?? false}
      pickerSource="files"
      onOpenPicker={props.onOpenPicker}
      onClosePicker={props.onClosePicker}
      onSubmit={props.onSubmit}
      onEditLast={props.onEditLast}
      placeholder="Message #general"
    />
  );
}

function setup(options: Options = {}) {
  const calls = {
    onSubmit: vi.fn((event: FormEvent) => event.preventDefault()),
    onOpenPicker: vi.fn(),
    onClosePicker: vi.fn(),
    stop: vi.fn(),
    onTextInput: vi.fn(),
  };
  const view = render(
    <TooltipProvider>
      <Harness {...options} {...calls} />
    </TooltipProvider>,
  );
  const box = () => screen.getByRole("combobox");
  const type = (value: string) => fireEvent.change(box(), { target: { value } });
  const key = (name: string, init: KeyboardEventInit = {}) =>
    fireEvent.keyDown(box(), { key: name, ...init });
  return { ...calls, box, type, key, view };
}

afterEach(() => {
  cleanup();
  api.session += 1;
  vi.clearAllMocks();
});

describe("writing a message", () => {
  it("sends on Enter, keeps a new line on Shift+Enter, and never sends an empty message", () => {
    const view = setup();
    expect(screen.getByRole("combobox", { name: "Message this channel" })).toHaveProperty(
      "placeholder",
      "Message #general",
    );
    view.key("Enter");
    expect(view.onSubmit).not.toHaveBeenCalled();
    view.type("Hello there");
    expect(view.onTextInput).toHaveBeenCalledWith("Hello there");
    view.key("Enter", { shiftKey: true });
    expect(view.onSubmit).not.toHaveBeenCalled();
    view.key("Enter", { keyCode: 229 });
    expect(view.onSubmit).not.toHaveBeenCalled();
    view.key("Enter");
    expect(view.onSubmit).toHaveBeenCalledTimes(1);
    expect(view.stop).toHaveBeenCalled();
  });

  it("sends with the send button once there is something to send", () => {
    const view = setup({ isConversation: false });
    screen.getByRole("combobox", { name: "Message this Space" });
    const send = screen.getByRole("button", { name: "Send message" });
    expect(send).toHaveProperty("disabled", true);
    view.type("Ship it");
    expect(send).toHaveProperty("disabled", false);
    fireEvent.click(send);
    expect(view.onSubmit).toHaveBeenCalledTimes(1);
  });

  it("edits the last message with the up arrow while the box is empty", () => {
    const onEditLast = vi.fn();
    const view = setup({ onEditLast });
    view.key("ArrowUp", { shiftKey: true });
    expect(onEditLast).not.toHaveBeenCalled();
    view.key("ArrowUp");
    expect(onEditLast).toHaveBeenCalledTimes(1);
    view.type("draft");
    view.key("ArrowUp");
    expect(onEditLast).toHaveBeenCalledTimes(1);
  });

  it("counts down the characters left near the limit and refuses a message that is too long", () => {
    setup();
    expect(screen.queryByLabelText(/characters left/)).toBeNull();
    act(() => seen.draft!.setText("a".repeat(2500)));
    expect(screen.getByLabelText("500 characters left").textContent).toBe("500");
    act(() => seen.draft!.setText("a".repeat(3010)));
    expect(screen.getByLabelText("Message is too long").textContent).toBe("-10");
    expect(screen.getByRole("button", { name: "Send message" })).toHaveProperty("disabled", true);
  });

  it("adds a picked emoji to the end of the message", () => {
    const view = setup();
    view.type("Done");
    fireEvent.click(screen.getByRole("button", { name: "Pick party" }));
    expect(view.box()).toHaveProperty("value", "Done🎉");
  });

  it("replaces just the selected text when picking an emoji", async () => {
    const view = setup();
    view.type("Left selected right");
    const area = view.box() as HTMLTextAreaElement;
    area.setSelectionRange(5, 13);
    fireEvent.click(screen.getByRole("button", { name: "Pick party" }));
    expect(area.value).toBe("Left 🎉 right");
    await waitFor(() => expect(area.selectionStart).toBe(7));
  });

  it("says who is typing", () => {
    setup({ typingLabel: "Ana is typing" });
    screen.getByText("Ana is typing");
  });

  it("can't be written in where the person may not send", () => {
    setup({ canWrite: false });
    expect(screen.getByRole("combobox")).toHaveProperty("disabled", true);
    expect(screen.getByRole("combobox")).toHaveProperty(
      "placeholder",
      "You can't send messages in this channel.",
    );
    expect(screen.queryByRole("button", { name: "Send message" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Add to message" })).toBeNull();
  });
});

describe("mentioning someone", () => {
  it("lists people, roles and agents under their headings and picks one with the keyboard", async () => {
    const view = setup();
    view.type("hi @");
    const list = screen.getByRole("listbox", { name: "Suggestions" });
    expect(list.textContent).toContain("Members");
    expect(list.textContent).toContain("Roles");
    expect(list.textContent).toContain("Agents");
    expect(list.textContent).toContain("@Mods");
    expect(list.textContent).not.toContain("me@example.com");
    expect(view.box().getAttribute("aria-expanded")).toBe("true");

    view.key("ArrowDown");
    view.key("ArrowUp");
    view.key("ArrowUp");
    view.key("ArrowDown");
    view.key("Tab");
    await waitFor(() => expect(view.box()).toHaveProperty("value", "hi @Ana "));
    expect(screen.queryByRole("listbox")).toBeNull();
    expect(view.onSubmit).not.toHaveBeenCalled();
  });

  it("narrows the list as the name is typed and picks with the pointer", () => {
    const view = setup();
    view.type("@sco");
    const option = screen.getByText("Scout");
    expect(screen.queryByText("Ana")).toBeNull();
    fireEvent.pointerEnter(option);
    fireEvent.pointerDown(option);
    expect(view.box()).toHaveProperty("value", "@Scout ");
  });

  it("closes the list on Escape without leaving the message", () => {
    const view = setup();
    view.type("@");
    view.key("Escape");
    expect(screen.queryByRole("listbox")).toBeNull();
    expect(view.box()).toHaveProperty("value", "@");
    view.key("Enter");
    expect(view.onSubmit).toHaveBeenCalledTimes(1);
  });

  it("opens this computer's files when @files is typed", () => {
    const view = setup();
    view.type("look at @files");
    expect(view.onOpenPicker).toHaveBeenCalledWith("files");
    expect(view.box()).toHaveProperty("value", "look at ");
  });
});

describe("replying and attaching", () => {
  it("shows whose message is being answered and lets the reply go", () => {
    const view = setup();
    act(() => seen.draft!.setReplyToMessageId("m1"));
    screen.getByText("Replying to");
    screen.getByText("Ana");
    fireEvent.click(screen.getByRole("button", { name: "Cancel reply" }));
    expect(screen.queryByText("Replying to")).toBeNull();

    act(() => seen.draft!.setReplyToMessageId("m1"));
    view.key("Escape", { shiftKey: true });
    screen.getByText("Replying to");
    view.key("Escape");
    expect(screen.queryByText("Replying to")).toBeNull();
  });

  it("opens the picker from the add menu", () => {
    const view = setup();
    fireEvent.pointerDown(screen.getByRole("button", { name: "Add to message" }), {
      button: 0,
      ctrlKey: false,
    });
    fireEvent.click(screen.getByRole("menuitem", { name: "Upload file" }));
    expect(view.onOpenPicker).toHaveBeenCalledWith("files");
    fireEvent.pointerDown(screen.getByRole("button", { name: "Add to message" }), {
      button: 0,
      ctrlKey: false,
    });
    fireEvent.click(screen.getByRole("menuitem", { name: "Add from artifacts" }));
    expect(view.onOpenPicker).toHaveBeenCalledWith("space");
  });

  it("uploads picked files and adds picked artifacts, each removable before sending", async () => {
    api.uploadLibraryPath.mockResolvedValue({
      attachment: { id: "att-1", upload_id: "up-1", display_name: "notes.txt" },
    });
    const view = setup({ pickerOpen: true });
    const picker = await screen.findByRole("dialog", { name: "Pick from files" });
    expect(picker.textContent).toContain("0 waiting");

    fireEvent.click(screen.getByRole("button", { name: "Choose notes" }));
    await screen.findByText("notes.txt");
    expect(api.uploadLibraryPath).toHaveBeenCalledWith("space-1", "/home/notes.txt", "attachment", {
      conversationId: "conversation-1",
    });
    fireEvent.click(screen.getByRole("button", { name: "Choose plan" }));
    screen.getByText("Launch plan");
    expect(screen.getByRole("dialog", { name: "Pick from files" }).textContent).toContain(
      "2 waiting",
    );
    expect(screen.getByRole("button", { name: "Send message" })).toHaveProperty("disabled", false);

    fireEvent.click(screen.getByRole("button", { name: "Close picker" }));
    expect(view.onClosePicker).toHaveBeenCalled();

    const removes = screen.getAllByRole("button", { name: /Remove/ });
    expect(removes).toHaveLength(2);
    fireEvent.click(removes[1]!);
    expect(screen.queryByText("Launch plan")).toBeNull();
    fireEvent.click(screen.getAllByRole("button", { name: /Remove/ })[0]!);
    expect(screen.queryByText("notes.txt")).toBeNull();
    expect(api.discardUnsentAttachment).toHaveBeenCalledWith("space-1", "up-1");
  });
});
