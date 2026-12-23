import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";

const outside = vi.hoisted(() => ({ tokenize: vi.fn(), openExternalLink: vi.fn() }));
vi.mock("@/shared/lib/highlight/shiki_highlighter", () => ({ tokenize: outside.tokenize }));
vi.mock("@/shared/platform/open_external_link", () => ({
  openExternalLink: outside.openExternalLink,
}));

import { EmbeddedUniversalPreviewView } from "./EmbeddedUniversalPreviewView";

const runtime = {
  Error: () => null,
  readBytes: vi.fn(async () => new ArrayBuffer(0)),
};
const show = (name: string, more: { text?: string; truncated?: boolean; url?: string } = {}) =>
  render(
    <TooltipProvider>
      <EmbeddedUniversalPreviewView
        runtime={runtime}
        name={name}
        mimeType=""
        url={more.url ?? ""}
        text={
          more.text === undefined
            ? undefined
            : { text: more.text, truncated: more.truncated ?? false }
        }
      />
    </TooltipProvider>,
  );

beforeEach(() => {
  outside.tokenize.mockReset().mockResolvedValue([]);
  outside.openExternalLink.mockReset().mockResolvedValue(undefined);
});
afterEach(cleanup);

describe("a text file", () => {
  it("shows code in its colors", () => {
    const { container } = show("a.ts", { text: 'const a = "b";' });
    const block = container.querySelector("[data-slot='code-block']");
    expect(block?.querySelector("code")?.textContent).toBe('const a = "b";');
    expect(block?.querySelectorAll("code span").length).toBeGreaterThan(1);
    expect(screen.getByRole("button", { name: "Copy" })).toBeTruthy();
  });

  it("colors the languages a chat colors", async () => {
    outside.tokenize.mockResolvedValue([
      [
        { content: "def", color: "red" },
        { content: " a():", color: "blue" },
      ],
      [{ content: "  pass", color: "red" }],
    ]);
    const { container } = show("a.py", { text: "def a():\n  pass" });
    await waitFor(() => expect(container.querySelectorAll("pre code span")).toHaveLength(3));
    expect(container.querySelector("pre")?.textContent).toBe("def a():\n  pass");
    expect(outside.tokenize).toHaveBeenCalledWith("def a():\n  pass", "python");
  });

  it("leaves a very long file in one color", () => {
    const { container } = show("a.json", { text: `["${"a".repeat(70_000)}"]` });
    expect(container.querySelectorAll("code span")).toHaveLength(0);
  });

  it("shows plain text as it is, and doesn't offer to copy only its start", () => {
    const { container } = show("a.txt", { text: "Hello\nthere", truncated: true });
    expect(container.querySelector("[data-slot='code-text']")?.textContent).toBe("Hello\nthere");
    expect(screen.getByText("Showing the start of this file")).toBeTruthy();
    cleanup();
    show("a.css", { text: "a { color: red }", truncated: true });
    expect(screen.queryByRole("button", { name: "Copy" })).toBeNull();
  });
});

describe("a Markdown file", () => {
  it("opens web links outside and never loads a picture from the web", () => {
    const { container } = show("a.md", {
      text: "# Title\n\n[Site](https://a.test/x) [Near](./b.md)\n\n![Far](https://a.test/b.png)\n\n| a |\n| - |\n| 1 |",
    });
    expect(screen.getByRole("heading", { name: "Title" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Site" }));
    expect(outside.openExternalLink).toHaveBeenCalledWith("https://a.test/x");
    expect(screen.queryByRole("button", { name: "Near" })).toBeNull();
    expect(container.querySelector("img")).toBeNull();
    expect(screen.getByRole("table")).toBeTruthy();
  });
});

describe("a sound", () => {
  const play = vi.spyOn(HTMLMediaElement.prototype, "play");
  const pause = vi.spyOn(HTMLMediaElement.prototype, "pause");

  it("plays, moves and says when it can't be played", () => {
    play.mockResolvedValue(undefined);
    pause.mockReturnValue(undefined);
    const { container } = show("song.mp3", { url: "file://song.mp3" });
    const audio = container.querySelector("audio") as HTMLAudioElement;
    Object.defineProperty(audio, "duration", { value: 100, configurable: true });
    fireEvent.loadedMetadata(audio);
    fireEvent.click(screen.getByRole("button", { name: "Play song.mp3" }));
    expect(play).toHaveBeenCalled();
    fireEvent.play(audio);
    fireEvent.click(screen.getByRole("button", { name: "Pause song.mp3" }));
    expect(pause).toHaveBeenCalled();
    fireEvent.keyDown(screen.getByRole("slider"), { key: "ArrowRight" });
    expect(screen.getByRole("slider").getAttribute("aria-valuenow")).toBe("5");
    fireEvent.error(audio);
    expect(screen.getByText("This file couldn't be played.")).toBeTruthy();
  });
});
