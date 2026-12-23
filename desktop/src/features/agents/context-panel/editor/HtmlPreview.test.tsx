import { act, cleanup, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const htmlPreview = vi.hoisted(() => vi.fn());
vi.mock("@/features/agents/context-panel/files/files_api", () => ({ filesAPI: { htmlPreview } }));

import { HtmlPreview } from "./HtmlPreview";

beforeEach(() => htmlPreview.mockReset());
afterEach(cleanup);

describe("HtmlPreview", () => {
  it("shows the page in a sandboxed frame", async () => {
    htmlPreview.mockResolvedValue("<h1>Hi</h1>");
    render(<HtmlPreview path="/a/index.html" name="index.html" reloadKey={0} active />);
    const frame = (await screen.findByTitle("index.html")) as HTMLIFrameElement;
    expect(frame.getAttribute("srcdoc")).toBe("<h1>Hi</h1>");
    expect(frame.getAttribute("sandbox")).toBe("allow-forms allow-modals");
    expect(htmlPreview).toHaveBeenCalledWith("/a/index.html");
  });

  it("says why the page can't be shown, but keeps a shown page when a reload fails", async () => {
    htmlPreview.mockRejectedValueOnce(new Error("File is too big"));
    const view = render(<HtmlPreview path="/a.html" name="a.html" reloadKey={0} active />);
    expect((await screen.findByRole("alert")).textContent).toBe("File is too big");
    view.unmount();
    htmlPreview.mockResolvedValueOnce("<p>ok</p>");
    const again = render(<HtmlPreview path="/a.html" name="a.html" reloadKey={0} active />);
    await screen.findByTitle("a.html");
    htmlPreview.mockRejectedValueOnce("gone");
    await act(async () =>
      again.rerender(<HtmlPreview path="/a.html" name="a.html" reloadKey={1} active />),
    );
    expect(screen.getByTitle("a.html")).toBeTruthy();
  });

  it("shows nothing while hidden", () => {
    const { container } = render(
      <HtmlPreview path="/a.html" name="a.html" reloadKey={0} active={false} />,
    );
    expect(container.textContent).toBe("");
    expect(htmlPreview).not.toHaveBeenCalled();
  });
});
