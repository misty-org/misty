import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

const pickFiles = vi.hoisted(() => vi.fn());
vi.mock("@/shared/lib/file_pick", () => ({ pickFiles }));

import { MistyComposer } from "./MistyComposer";
import type { MistyImageAttachment } from "@/features/agents/conversations/state/conversation_types";

afterEach(cleanup);

const attachment: MistyImageAttachment = {
  id: "aiatt-1",
  name: "reference.png",
  mimeType: "image/png",
  byteSize: 20,
  width: 10,
  height: 10,
  previewUrl: "blob:reference",
  state: "ready",
};

describe("MistyComposer", () => {
  it("enforces the attachment limit", async () => {
    pickFiles.mockResolvedValue([new File(["image"], "second.png", { type: "image/png" })]);
    const onError = vi.fn();
    render(
      <MistyComposer
        value=""
        onChange={() => undefined}
        attachments={[attachment]}
        maxAttachments={1}
        onAddFiles={vi.fn()}
        onRemoveAttachment={vi.fn()}
        onSubmit={vi.fn()}
        onError={onError}
      />,
    );
    fireEvent.pointerDown(screen.getByRole("button", { name: "Add" }), {
      button: 0,
      pointerType: "mouse",
    });
    fireEvent.click(await screen.findByRole("menuitem", { name: "Attach files" }));
    await waitFor(() => expect(onError).toHaveBeenCalledWith("Misty accepts up to 1 image here."));
    expect(pickFiles).toHaveBeenCalledWith(expect.objectContaining({ multiple: false }));
  });

  it("puts the chat's controls in the bar and nothing under the box", () => {
    render(
      <MistyComposer
        value=""
        onChange={() => undefined}
        attachments={[]}
        maxAttachments={10}
        onAddFiles={vi.fn()}
        onRemoveAttachment={vi.fn()}
        onSubmit={vi.fn()}
        items={[
          { id: "goal", icon: () => null, label: "Set a goal", priority: 1, onSelect: vi.fn() },
        ]}
      />,
    );
    expect(screen.getByRole("toolbar", { name: "Message options" })).toBeDefined();
    expect(screen.queryByRole("group", { name: "Where this chat works" })).toBeNull();
  });
  it("opens screen capture from the attachment menu", async () => {
    const capture = vi.fn();
    render(
      <MistyComposer
        value=""
        onChange={vi.fn()}
        attachments={[]}
        maxAttachments={10}
        onAddFiles={vi.fn()}
        onRemoveAttachment={vi.fn()}
        onSubmit={vi.fn()}
        onCapture={capture}
      />,
    );
    fireEvent.pointerDown(screen.getByRole("button", { name: "Add" }), {
      button: 0,
      pointerType: "mouse",
    });
    expect(await screen.findByRole("menuitem", { name: "Attach files" })).toBeDefined();
    fireEvent.click(screen.getByRole("menuitem", { name: "Capture part of the screen" }));
    expect(capture).toHaveBeenCalledOnce();
  });
});

it("replaces the send action with stop while a conversation is working", () => {
  const stop = vi.fn();
  render(
    <MistyComposer
      value=""
      onChange={vi.fn()}
      attachments={[]}
      maxAttachments={4}
      onAddFiles={vi.fn()}
      onRemoveAttachment={vi.fn()}
      onSubmit={vi.fn()}
      sendControl={<button onClick={stop}>Stop response</button>}
    />,
  );
  expect(screen.queryByRole("button", { name: "Send message" })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Stop response" }));
  expect(stop).toHaveBeenCalledOnce();
});

it("disables the message field and ignores pasted files when unavailable", () => {
  const addFiles = vi.fn();
  render(
    <MistyComposer
      value=""
      onChange={vi.fn()}
      attachments={[]}
      maxAttachments={4}
      onAddFiles={addFiles}
      onRemoveAttachment={vi.fn()}
      onSubmit={vi.fn()}
      disabled
    />,
  );
  expect((screen.getByLabelText("Message") as HTMLTextAreaElement).disabled).toBe(true);
  fireEvent.paste(document.querySelector("[data-misty-universal-composer]")!, {
    clipboardData: { files: [new File(["image"], "image.png", { type: "image/png" })] },
  });
  expect(addFiles).not.toHaveBeenCalled();
});

it("sends once on Enter and preserves newline and IME input", () => {
  const submit = vi.fn();
  const props = {
    value: "Hello",
    onChange: vi.fn(),
    attachments: [],
    maxAttachments: 4,
    onAddFiles: vi.fn(),
    onRemoveAttachment: vi.fn(),
    onSubmit: submit,
  };
  const view = render(<MistyComposer {...props} />);
  const input = screen.getByLabelText("Message");
  fireEvent.keyDown(input, { key: "Enter", shiftKey: true });
  fireEvent.keyDown(input, { key: "Enter", isComposing: true });
  expect(submit).not.toHaveBeenCalled();
  fireEvent.keyDown(input, { key: "Enter" });
  expect(submit).toHaveBeenCalledTimes(1);
  view.rerender(
    <MistyComposer
      {...props}
      onKeyDown={(event) => {
        if (event.key === "Enter") {
          event.preventDefault();
          submit();
        }
      }}
    />,
  );
  fireEvent.keyDown(input, { key: "Enter" });
  expect(submit).toHaveBeenCalledTimes(2);
});

it("does not send on Enter with a pending attachment", () => {
  const submit = vi.fn();
  render(
    <MistyComposer
      value="Wait for upload"
      onChange={vi.fn()}
      attachments={[{ ...attachment, state: "uploading" }]}
      maxAttachments={4}
      onAddFiles={vi.fn()}
      onRemoveAttachment={vi.fn()}
      onSubmit={submit}
    />,
  );
  fireEvent.keyDown(screen.getByLabelText("Message"), { key: "Enter" });
  expect(submit).not.toHaveBeenCalled();
});

it("renders safely when attachments are omitted", () => {
  const submit = vi.fn();
  render(
    <MistyComposer
      value="Hello Core"
      onChange={vi.fn()}
      onSubmit={submit}
    />,
  );
  fireEvent.keyDown(screen.getByLabelText("Message"), { key: "Enter" });
  expect(submit).toHaveBeenCalledOnce();
});
