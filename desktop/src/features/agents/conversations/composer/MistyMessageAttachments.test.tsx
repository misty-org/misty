import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";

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
  });
  it("shows nothing without attachments", () => {
    expect(render(<MistyMessageAttachments />).container.textContent).toBe("");
  });

  it("shows pictures held in memory at once", () => {
    render(<MistyMessageAttachments attachments={[attachment("a", "data:image/png;base64,AA")]} />);
    expect(screen.getByAltText("a.png").getAttribute("src")).toBe("data:image/png;base64,AA");
  });
});
