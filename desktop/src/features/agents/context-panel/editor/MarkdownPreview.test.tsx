import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const m = vi.hoisted(() => ({ openFile: vi.fn(), openLink: vi.fn() }));
vi.mock("@/features/agents/runs/markdown/MistyMarkdown", () => ({
  MistyMarkdown: (props: { children: string }) => (
    <div dangerouslySetInnerHTML={{ __html: props.children }} />
  ),
}));
vi.mock("@/features/agents/context-panel/files/files_api", () => ({
  imageFileUrl: (path: string) => `misty-file://${path}`,
  imageBlobUrl: async (path: string) => `blob:${path}`,
}));
vi.mock("@/features/agents/context-panel/files/files_store", () => ({
  useFilesStore: { getState: () => ({ openFile: m.openFile }) },
}));
vi.mock("@/shared/platform/open_external_link", () => ({ openExternalLink: m.openLink }));

import { MarkdownPreview } from "./MarkdownPreview";

const doc = `
<p>Apples and apples. <a href="https://example.com">site</a> <a href="mailto:a@b.c">mail</a></p>
<p><a href="../guide/setup.md#top">setup</a> <a href="#local">anchor</a></p>
<img alt="local" src="./img/shot.png"><img alt="remote" src="https://x.test/a.png"><img alt="other" src="notes.txt">
`;

beforeEach(() => {
  m.openFile.mockReset();
  m.openLink.mockReset();
  vi.spyOn(window, "requestAnimationFrame").mockImplementation((callback) => {
    callback(0);
    return 0;
  });
  if (!Range.prototype.getBoundingClientRect)
    Range.prototype.getBoundingClientRect = () =>
      ({ top: 0, bottom: 0, left: 0, right: 0, height: 0, width: 0 }) as DOMRect;
});
afterEach(cleanup);

function Harness(props: {
  path?: string;
  open?: boolean;
  onSearchOpenChange?(open: boolean): void;
}) {
  return (
    <MarkdownPreview
      path={props.path ?? "/repo/docs/readme.md"}
      draft={doc}
      searchOpen={props.open ?? false}
      onSearchOpenChange={props.onSearchOpenChange}
    />
  );
}

describe("MarkdownPreview", () => {
  it("loads local pictures from the file's folder and leaves web ones alone", () => {
    render(<Harness />);
    expect(screen.getByAltText("local").getAttribute("src")).toBe(
      "misty-file:///repo/docs/img/shot.png",
    );
    expect(screen.getByAltText("remote").getAttribute("src")).toBe("https://x.test/a.png");
    expect(screen.getByAltText("other").getAttribute("src")).toBe("notes.txt");
  });

  it("fetches the pictures of a file on another computer", async () => {
    render(<Harness path="device:mini:/repo/docs/readme.md" />);
    await vi.waitFor(() =>
      expect(screen.getByAltText("local").getAttribute("src")).toBe(
        "blob:device:mini:/repo/docs/img/shot.png",
      ),
    );
  });

  it("opens web links outside and file links in the editor", () => {
    render(<Harness />);
    fireEvent.click(screen.getByText("site"));
    fireEvent.click(screen.getByText("mail"));
    expect(m.openLink).toHaveBeenCalledWith("https://example.com");
    expect(m.openLink).toHaveBeenCalledWith("mailto:a@b.c");
    fireEvent.click(screen.getByText("setup"));
    expect(m.openFile).toHaveBeenCalledWith("/repo/guide/setup.md");
    fireEvent.click(screen.getByText("anchor"));
    expect(m.openFile).toHaveBeenCalledTimes(1);
    fireEvent.click(screen.getAllByRole("paragraph")[0]!);
  });

  it("finds words in the document and steps through them", async () => {
    const onSearchOpenChange = vi.fn();
    render(<Harness open onSearchOpenChange={onSearchOpenChange} />);
    const field = screen.getByPlaceholderText("Find");
    fireEvent.change(field, { target: { value: "apples" } });
    expect(await screen.findByText("1/2")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Next match" }));
    expect(screen.getByText("2/2")).toBeTruthy();
    fireEvent.keyDown(field, { key: "Enter", shiftKey: true });
    expect(screen.getByText("1/2")).toBeTruthy();
    fireEvent.keyDown(field, { key: "Enter" });
    fireEvent.click(screen.getByRole("button", { name: "Previous match" }));
    expect(screen.getByText("1/2")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Match case" }));
    expect(screen.getByText("1/1")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Match case" }));
    fireEvent.click(screen.getByRole("button", { name: "Whole word" }));
    fireEvent.change(field, { target: { value: "apple" } });
    expect(screen.getByText("No results")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Whole word" }));
    fireEvent.click(screen.getByRole("button", { name: "Regular expression" }));
    fireEvent.change(field, { target: { value: "app.es" } });
    expect(screen.getByText("1/2")).toBeTruthy();
    fireEvent.keyDown(field, { key: "Escape" });
    expect(onSearchOpenChange).toHaveBeenCalledWith(false);
    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(onSearchOpenChange).toHaveBeenCalledTimes(2);
  });

  it("clears its search when closed", async () => {
    const view = render(<Harness open />);
    fireEvent.change(screen.getByPlaceholderText("Find"), { target: { value: "apples" } });
    await screen.findByText("1/2");
    act(() => view.rerender(<Harness open={false} />));
    expect(screen.queryByPlaceholderText("Find")).toBeNull();
    view.unmount();
  });
});
