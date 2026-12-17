import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import { afterEach, expect, it, vi } from "vitest";
import {
  attachmentAccess,
  selectedOtherDevice,
} from "@/features/agents/channel-threads/attachment_access";
import type { MistyImageAttachment } from "@/features/agents/conversations/state/conversation_types";
import { MistyComposer } from "./MistyComposer";

const pickFiles = vi.hoisted(() => vi.fn());
vi.mock("@/shared/lib/file_pick", () => ({ pickFiles }));
const send = vi.fn();
const queue = vi.fn();
const review = vi.fn();
const image = new File(["png"], "notes.png", { type: "image/png" });
const text = new File(["text"], "notes.txt", { type: "text/plain" });
const local = {
  privateChannel: true,
  canReview: true,
  engine: "claude",
  otherDevice: false,
  browserAttached: false,
};
const shared = { ...local, privateChannel: false, canReview: false };

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

function Composer({ target = shared, preparing = false }) {
  const [files, setFiles] = useState<File[]>([]);
  const access = attachmentAccess(target);
  const privateReview = target.canReview && files.length > 0;
  const attachments = files.map((file): MistyImageAttachment => ({
    id: file.name,
    name: file.name,
    mimeType: file.type as MistyImageAttachment["mimeType"],
    state: preparing ? "uploading" : "ready",
    byteSize: file.size,
    width: 1,
    height: 1,
    previewUrl: "blob:notes",
  }));
  return (
    <MistyComposer
      value="Keep my text"
      attachmentAccess={access}
      attachments={attachments}
      maxAttachments={4}
      onAddFiles={setFiles}
      onCapture={() => setFiles([image])}
      onRemoveAttachment={() => setFiles([])}
      onChange={vi.fn()}
      submitLabel={privateReview ? "Review private run" : undefined}
      onSubmit={privateReview ? review : send}
      onQueue={queue}
    />
  );
}

const field = () => screen.getByRole("textbox", { name: "Message" });
function paste() {
  fireEvent.paste(field(), { clipboardData: { files: [image], getData: () => "" } });
}

it("labels both file choices before selection and keeps the text usable without attachments", async () => {
  render(<Composer />);
  expect(screen.queryByRole("alert")).toBeNull();
  fireEvent.keyDown(screen.getByRole("button", { name: "Add" }), { key: "Enter" });
  const note = await screen.findByRole("note");
  expect(note.textContent).toContain("Shared threads send text only");
  expect(note.textContent).toContain("Files stay on this Mac");
  const attach = screen.getByRole("menuitem", { name: "Attach files" });
  const capture = screen.getByRole("menuitem", { name: "Capture part of the screen" });
  expect(attach.getAttribute("aria-describedby")).toBe(note.id);
  expect(capture.getAttribute("aria-describedby")).toBe(note.id);
  expect(pickFiles).not.toHaveBeenCalled();
  fireEvent.click(capture);
  expect((await screen.findByRole("alert")).textContent).toContain("private Claude Code or Codex");
  expect(send).not.toHaveBeenCalled();
});

it.each(["picker", "paste", "drop"])(
  "blocks shared %s files from reservation through preparation",
  async (source) => {
    const view = render(<Composer preparing />);
    if (source === "picker") {
      pickFiles.mockResolvedValueOnce([text]);
      fireEvent.keyDown(screen.getByRole("button", { name: "Add" }), { key: "Enter" });
      fireEvent.click(await screen.findByRole("menuitem", { name: "Attach files" }));
    } else if (source === "paste") paste();
    else fireEvent.drop(field(), { dataTransfer: { types: ["Files"], files: [text] } });

    const warning = await screen.findByRole("alert");
    expect(warning.textContent).toContain("Remove files to send here");
    expect(field().getAttribute("aria-describedby")).toContain(warning.id);
    expect(warning.textContent).toContain("private Claude Code or Codex chat on this Mac");
    view.rerender(<Composer />);
    fireEvent.keyDown(field(), { key: "Enter" });
    fireEvent.keyDown(field(), { key: "Enter", metaKey: true, ctrlKey: true });
    fireEvent.click(screen.getByRole("button", { name: "Send message" }));
    expect(send).not.toHaveBeenCalled();
    expect(queue).not.toHaveBeenCalled();
    expect(review).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: /Remove notes/ }));
    expect(screen.queryByRole("alert")).toBeNull();
    expect((field() as HTMLTextAreaElement).value).toBe("Keep my text");
    fireEvent.keyDown(field(), { key: "Enter" });
    expect(send).toHaveBeenCalledOnce();
  },
);

it("updates file eligibility with the live destination and only opens review on request", () => {
  const view = render(<Composer target={local} />);
  paste();
  expect(screen.getByText(/Nothing runs until you approve/)).toBeTruthy();
  for (const [target, hint] of [
    [shared, "Shared threads send text only"],
    [{ ...local, canReview: false }, "idle"],
    [{ ...local, otherDevice: true }, "Select this Mac"],
    [{ ...local, engine: "agy" }, "Claude Code or Codex"],
    [{ ...local, browserAttached: true }, "Detach the browser"],
  ] as const) {
    view.rerender(<Composer target={target} />);
    expect(screen.getByRole("alert").textContent).toContain(hint);
    expect(screen.queryByText(/Nothing runs until you approve/)).toBeNull();
    fireEvent.keyDown(field(), { key: "Enter" });
  }
  view.rerender(<Composer target={{ ...local, engine: "codex" }} />);
  expect(screen.queryByRole("alert")).toBeNull();
  expect(review).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Review private run" }));
  expect(review).toHaveBeenCalledOnce();
  expect(send).not.toHaveBeenCalled();
  expect(queue).not.toHaveBeenCalled();
});

it("respects an explicit local device choice over the channel default", () => {
  const choices = {
    byChannel: { first: { devices: [], default_device_id: "other" } },
    pickedByChannel: {},
    localDeviceId: "here",
  };
  expect(selectedOtherDevice(choices, "first")).toBe(true);
  expect(selectedOtherDevice({ ...choices, pickedByChannel: { first: "here" } }, "first")).toBe(
    false,
  );
  expect(selectedOtherDevice(choices, "next")).toBe(false);
});
