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
  it("offers separate follow-up actions only while a text draft can be queued", () => {
    const onSubmit = vi.fn();
    const onQueue = vi.fn();
    const props = { value: "Follow up", onSubmit, onQueue, onChange: vi.fn() };
    const view = render(<MistyComposer {...props} />);
    const input = screen.getByLabelText("Message");
    const mod = navigator.platform.includes("Mac") ? { metaKey: true } : { ctrlKey: true };
    fireEvent.keyDown(input, { key: "Enter", ...mod });
    fireEvent.keyDown(input, { key: "Enter", ...mod, repeat: true });
    fireEvent.keyDown(input, { key: "Enter", ...mod, isComposing: true });
    fireEvent.keyDown(input, { key: "Enter", ...mod, shiftKey: true });
    fireEvent.click(screen.getByRole("button", { name: "Queue message" }));
    fireEvent.click(screen.getByRole("button", { name: "Steer message" }), mod);
    expect(onQueue).toHaveBeenCalledTimes(3);
    expect(onSubmit).not.toHaveBeenCalled();
    fireEvent.keyDown(input, { key: "Enter" });
    fireEvent.click(screen.getByRole("button", { name: "Steer message" }));
    expect(onSubmit).toHaveBeenCalledTimes(2);
    view.rerender(<MistyComposer {...props} sendBlocked />);
    fireEvent.keyDown(input, { key: "Enter", ...mod });
    fireEvent.click(screen.getByRole("button", { name: "Queue message" }));
    expect(onQueue).toHaveBeenCalledTimes(3);
    view.rerender(<MistyComposer {...props} attachments={[attachment]} />);
    expect(screen.queryByRole("button", { name: "Queue message" })).toBeNull();
  });

  it("navigates prepared images only and keeps gallery keys out of the message", async () => {
    const onSubmit = vi.fn();
    const onEditAttachment = vi.fn();
    const next = { ...attachment, id: "next", name: "next.png", previewUrl: "blob:next" };
    const files: MistyImageAttachment[] = [
      attachment,
      { ...attachment, id: "failed", state: "failed" },
      { ...attachment, id: "notes", mimeType: "text/plain" },
      next,
    ];
    const props = { value: "A draft", onSubmit, onEditAttachment, onChange: vi.fn() };
    const view = render(<MistyComposer {...props} attachments={files} />);
    fireEvent.click(screen.getByRole("button", { name: "Preview reference.png" }));
    const dialog = await screen.findByRole("dialog");
    expect(dialog.textContent).toContain("1 of 2");
    fireEvent.keyDown(dialog, { key: "ArrowRight" });
    expect(dialog.textContent).toContain("next.png");
    const viewer = screen.getByRole("region", { name: "next.png, zoomable image" });
    fireEvent.keyDown(viewer, { key: "Enter" });
    expect(dialog.textContent).toContain("200% zoom");
    fireEvent.load(viewer.querySelector("img")!);
    expect(screen.getByRole("button", { name: "Annotate image" })).toBeTruthy();
    view.rerender(<MistyComposer {...props} attachments={[attachment]} />);
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(onSubmit).not.toHaveBeenCalled();
    expect(onEditAttachment).not.toHaveBeenCalled();
  });
  it("keeps invalid prompts editable while blocking both submit paths", () => {
    const submit = vi.fn();
    const props = { value: "Too long", onChange: vi.fn(), onSubmit: submit };
    const { rerender } = render(<MistyComposer {...props} validationMessage="Split this prompt" />);
    const field = screen.getByLabelText("Message");
    expect(field.hasAttribute("disabled")).toBe(false);
    expect(screen.getByRole("alert").textContent).toBe("Split this prompt");
    fireEvent.keyDown(field, { key: "Enter" });
    fireEvent.click(screen.getByRole("button", { name: "Send message" }));
    expect(submit).not.toHaveBeenCalled();
    rerender(<MistyComposer {...props} value="Short" />);
    fireEvent.keyDown(field, { key: "Enter" });
    expect(submit).toHaveBeenCalledTimes(1);
  });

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
  fireEvent.keyDown(input, { key: "Enter", repeat: true });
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
  render(<MistyComposer value="Hello Core" onChange={vi.fn()} onSubmit={submit} />);
  fireEvent.keyDown(screen.getByLabelText("Message"), { key: "Enter" });
  expect(submit).toHaveBeenCalledOnce();
});

describe("T3 clipboard intake", () => {
  const image = new File(["png"], "photo.png", { type: "image/png" });
  const clipboard = (plain: string, files: File[] = [], html = "") => ({
    clipboardData: {
      files,
      getData: (mime: string) => (mime === "text/plain" ? plain : html),
    },
  });
  function composer(max = 4, existing: MistyImageAttachment[] = []) {
    const add = vi.fn();
    const submit = vi.fn();
    render(
      <MistyComposer
        value="Existing"
        onChange={vi.fn()}
        onSubmit={submit}
        onAddFiles={add}
        attachments={existing}
        maxAttachments={max}
        foldLargePastes
      />,
    );
    return { input: screen.getByLabelText("Message"), add, submit };
  }
  it("keeps text native, skips preview bitmaps and attaches genuine pictures alongside text", () => {
    const { input, add, submit } = composer();
    expect(fireEvent.paste(input, clipboard("Copy", [image], "<p>Copy</p>"))).toBe(true);
    expect(add).not.toHaveBeenCalled();
    expect(fireEvent.paste(input, clipboard("Copy", [image], "<p>Copy</p><img>"))).toBe(true);
    expect(add).toHaveBeenCalledExactlyOnceWith([image]);
    expect(submit).not.toHaveBeenCalled();
  });
  it.each([
    ["photo.png", ""],
    ["https://example.invalid/photo.png", "<img>"],
    ["", ""],
  ])("does not double-paste the name or link accompanying a copied file %s", (text, html) => {
    const { input, add } = composer();
    expect(fireEvent.paste(input, clipboard(text, [image], html))).toBe(false);
    expect(add).toHaveBeenCalledExactlyOnceWith([image]);
  });
  it("turns a long multibyte excerpt into a uniquely named text attachment without sending", () => {
    const { input, add, submit } = composer(4, [{ ...attachment, name: "PASTED-text.txt" }]);
    const text = "猫".repeat(11_000);
    expect(fireEvent.paste(input, clipboard(text))).toBe(false);
    const file = add.mock.calls[0]![0][0] as File;
    expect(file.name).toBe("pasted-text-2.txt");
    expect(file.type).toBe("text/plain");
    expect(file.size).toBe(33_000);
    expect(submit).not.toHaveBeenCalled();
  });
  it("respects Paste as Text once including non-Latin keyboard layouts", () => {
    const { input, add } = composer();
    const mac = navigator.platform.includes("Mac");
    const paste = clipboard("x".repeat(32 * 1024), [image], "<img>");
    fireEvent.keyDown(input, {
      key: "м",
      code: "KeyV",
      shiftKey: true,
      metaKey: mac,
      ctrlKey: !mac,
    });
    expect(fireEvent.paste(input, paste)).toBe(true);
    expect(add).not.toHaveBeenCalled();
    expect(fireEvent.paste(input, paste)).toBe(false);
    expect(add).toHaveBeenCalledExactlyOnceWith([image]);
  });
  it.each([
    [1, 32 * 1024],
    [2, 1024 * 1024 + 1],
  ])("keeps text inline when a file cannot fit (%s slots, %s bytes)", (max, bytes) => {
    const { input, add } = composer(max, [attachment]);
    expect(fireEvent.paste(input, clipboard("a".repeat(bytes)))).toBe(true);
    expect(add).not.toHaveBeenCalled();
  });
});

it("lets a person retry a failed attachment without sending the draft", () => {
  const retry = vi.fn();
  const submit = vi.fn();
  const failed: MistyImageAttachment = { ...attachment, state: "failed", error: "Storage is full" };
  render(
    <MistyComposer
      value="hello"
      onChange={vi.fn()}
      onSubmit={submit}
      attachments={[failed]}
      onRetryAttachment={retry}
    />,
  );
  expect(screen.getByRole("alert").textContent).toBe("Storage is full");
  fireEvent.keyDown(screen.getByLabelText("Message"), { key: "Enter" });
  fireEvent.click(screen.getByRole("button", { name: "Retry reference.png" }));
  expect(retry).toHaveBeenCalledExactlyOnceWith(failed);
  expect(submit).not.toHaveBeenCalled();
});

it("routes a prepared file-only draft to review, never to the queue or a shared route", () => {
  const onSubmit = vi.fn();
  const onQueue = vi.fn();
  const props = {
    value: "",
    onSubmit,
    onQueue,
    onChange: vi.fn(),
    submitLabel: "Review private run",
    attachments: [attachment],
  };
  const view = render(<MistyComposer {...props} />);
  const field = screen.getByLabelText("Message");
  fireEvent.keyDown(field, { key: "Enter", metaKey: true });
  fireEvent.click(screen.getByRole("button", { name: "Review private run" }));
  expect(onSubmit).toHaveBeenCalledTimes(2);
  view.rerender(<MistyComposer {...props} validationMessage="This thread is shared." />);
  fireEvent.keyDown(field, { key: "Enter" });
  fireEvent.click(screen.getByRole("button", { name: "Review private run" }));
  expect(onSubmit).toHaveBeenCalledTimes(2);
  expect(onQueue).not.toHaveBeenCalled();
});
it("queues by default, uses the one-time reverse shortcut and keeps multiline newline behavior", () => {
  const onSubmit = vi.fn(),
    onQueue = vi.fn();
  const props = { onChange: vi.fn(), onSubmit, onQueue };
  const view = render(
    <MistyComposer
      {...props}
      value="next"
      sendShortcut="mod-enter-multiline"
      followUpBehavior="queue"
    />,
  );
  const input = screen.getByLabelText("Message");
  const mod = navigator.platform.includes("Mac") ? { metaKey: true } : { ctrlKey: true };
  fireEvent.keyDown(input, { key: "Enter" });
  expect(onQueue).toHaveBeenCalledOnce();
  fireEvent.keyDown(input, { key: "Enter", ...mod });
  expect(onSubmit).toHaveBeenCalledOnce();
  view.rerender(
    <MistyComposer
      {...props}
      value={"two\nlines"}
      sendShortcut="mod-enter-multiline"
      followUpBehavior="queue"
    />,
  );
  expect(fireEvent.keyDown(input, { key: "Enter" })).toBe(true);
  fireEvent.keyDown(input, { key: "Enter", ...mod });
  fireEvent.keyDown(input, { key: "Enter", ...mod, shiftKey: true });
  fireEvent.keyDown(input, { key: "Enter", ...mod, shiftKey: true, repeat: true });
  fireEvent.keyDown(input, { key: "Enter", ...mod, isComposing: true });
  expect(onQueue).toHaveBeenCalledTimes(2);
  expect(onSubmit).toHaveBeenCalledTimes(2);
  fireEvent.click(screen.getByRole("button", { name: "Queue message" }));
  fireEvent.click(screen.getByRole("button", { name: "Queue message" }), mod);
  expect(onQueue).toHaveBeenCalledTimes(3);
  expect(onSubmit).toHaveBeenCalledTimes(3);
  view.rerender(
    <MistyComposer
      {...props}
      value="one"
      sendShortcut="mod-enter"
      followUpBehavior="queue"
      sendBlocked
    />,
  );
  fireEvent.keyDown(input, { key: "Enter", ...mod });
  fireEvent.keyDown(input, { key: "Enter", ...mod, shiftKey: true });
  expect(onQueue).toHaveBeenCalledTimes(3);
  expect(onSubmit).toHaveBeenCalledTimes(3);
});
