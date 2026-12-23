import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const readAgentsImage = vi.hoisted(() => vi.fn());
vi.mock("@/features/agents/agents_runtime", () => ({ readAgentsImage }));

import { MistyMessageAttachments } from "./MistyMessageAttachments";

const attachment = (id: string, previewUrl = "", name = `${id}.png`) =>
  ({
    id,
    name,
    previewUrl,
    mimeType: "image/png",
    byteSize: 1,
    width: 1,
    height: 1,
    progress: 1,
    state: "ready",
  }) as never;

let urls = 0;
beforeEach(() => {
  readAgentsImage.mockReset();
  URL.createObjectURL = vi.fn(() => `blob:kept-${++urls}`);
  URL.revokeObjectURL = vi.fn();
});
afterEach(cleanup);

describe("MistyMessageAttachments", () => {
  it("opens sent pictures read-only, separating documents from the gallery", async () => {
    render(
      <MistyMessageAttachments
        attachments={[
          attachment("one", "blob:one"),
          {
            id: "notes",
            name: "Notes.txt",
            previewUrl: "blob:notes",
            mimeType: "text/plain",
            byteSize: 23,
            width: 1,
            height: 1,
            state: "ready",
          },
          attachment("two", "blob:two"),
        ]}
      />,
    );
    expect(screen.getByText("Notes.txt")).toBeTruthy();
    expect(screen.getAllByRole("img")).toHaveLength(2);
    fireEvent.click(screen.getByRole("button", { name: "Preview two.png" }));
    const dialog = await screen.findByRole("dialog", { name: "two.png" });
    fireEvent.load(dialog.querySelector("img")!);
    expect(screen.queryByRole("button", { name: "Annotate image" })).toBeNull();
    fireEvent.keyDown(dialog, { key: "ArrowRight" });
    expect(dialog.textContent).toContain("one.png");
    expect(readAgentsImage).not.toHaveBeenCalled();
  });
  it("shows nothing without attachments", () => {
    expect(render(<MistyMessageAttachments />).container.textContent).toBe("");
  });

  it("shows pictures held in memory at once", () => {
    render(<MistyMessageAttachments attachments={[attachment("a", "data:image/png;base64,AA")]} />);
    expect(screen.getByAltText("a.png").getAttribute("src")).toBe("data:image/png;base64,AA");
    expect(readAgentsImage).not.toHaveBeenCalled();
  });

  it("reads a saved picture once and reuses it", async () => {
    readAgentsImage.mockResolvedValue(new Blob(["x"]));
    const view = render(
      <MistyMessageAttachments attachments={[attachment("saved-1", "misty://x")]} />,
    );
    const picture = await screen.findByAltText("saved-1.png");
    expect(picture.getAttribute("src")).toMatch(/^blob:kept-/);
    view.unmount();
    render(<MistyMessageAttachments attachments={[attachment("saved-1", "misty://x")]} />);
    expect(screen.getByAltText("saved-1.png").getAttribute("src")).toMatch(/^blob:kept-/);
    expect(readAgentsImage).toHaveBeenCalledTimes(1);
  });

  it("keeps a placeholder when a picture can't be read, and forgets the oldest past its limit", async () => {
    readAgentsImage.mockRejectedValueOnce(new Error("gone"));
    render(<MistyMessageAttachments attachments={[attachment("broken", "misty://b")]} />);
    await vi.waitFor(() => expect(readAgentsImage).toHaveBeenCalledWith("broken"));
    expect(screen.queryByAltText("broken.png")).toBeNull();
    cleanup();
    readAgentsImage.mockResolvedValue(new Blob(["x"]));
    const many = Array.from({ length: 201 }, (_, index) =>
      attachment(`many-${index}`, "misty://m"),
    );
    render(<MistyMessageAttachments attachments={many} />);
    await vi.waitFor(() => expect(screen.getAllByRole("img")).toHaveLength(201));
    expect(URL.revokeObjectURL).toHaveBeenCalled();
  });
});
