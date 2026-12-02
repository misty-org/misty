import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { AnnotationMark } from "@misty/ui";
import type * as UiModule from "@misty/ui";

const invoke = vi.hoisted(() => vi.fn());
const notify = vi.hoisted(() => vi.fn());
const renderAnnotatedPicture = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("@misty/ui", async (importOriginal) => ({
  ...(await importOriginal<typeof UiModule>()),
  notify,
  renderAnnotatedPicture,
  AnnotationCanvas: (props: {
    tool: string;
    color: string;
    marks: AnnotationMark[];
    onMarksChange(marks: AnnotationMark[]): void;
  }) => (
    <button
      type="button"
      onClick={() =>
        props.onMarksChange([
          ...props.marks,
          { tool: props.tool, color: props.color, points: [{ x: 1, y: 2 }] } as AnnotationMark,
        ])
      }
    >
      {`Draw, ${props.marks.length} marks`}
    </button>
  ),
}));

import { takeWebPicture, WebAnnotatePage } from "./WebAnnotate";

const picture = { src: "data:image/png;base64,AAAA", width: 640, height: 480 };

beforeEach(() => {
  invoke.mockReset();
  notify.mockReset();
  renderAnnotatedPicture.mockReset().mockResolvedValue(new Blob(["png"], { type: "image/png" }));
});

afterEach(cleanup);

function annotate(title = "Example: a/b") {
  const props = { onAddToChat: vi.fn(async (_file: File) => undefined), onClose: vi.fn() };
  render(<WebAnnotatePage picture={picture} title={title} {...props} />);
  return props;
}

const draw = () => fireEvent.click(screen.getByRole("button", { name: /^Draw/ }));

it("takes a picture of the page at its size", async () => {
  Object.defineProperty(HTMLImageElement.prototype, "decode", {
    configurable: true,
    value: () => Promise.resolve(),
  });
  invoke.mockResolvedValue({ dataUrl: picture.src });
  await expect(takeWebPicture("page-1")).resolves.toMatchObject({ src: picture.src });
  expect(invoke).toHaveBeenCalledWith("browser_webview_picture", {
    request: { id: "page-1", width: 1280 },
  });
  invoke.mockResolvedValue({});
  await expect(takeWebPicture("page-1")).rejects.toThrow("The page's picture couldn't be taken.");
});

it("adds nothing until something is drawn, then adds the marked-up picture", async () => {
  const props = annotate();
  const add = screen.getByRole("button", { name: "Add to chat" }) as HTMLButtonElement;
  expect(add.disabled).toBe(true);
  fireEvent.click(screen.getByRole("button", { name: "Rectangle" }));
  fireEvent.click(screen.getByRole("radio", { name: "Blue" }));
  draw();
  expect(add.disabled).toBe(false);
  fireEvent.click(add);
  await waitFor(() => expect(props.onClose).toHaveBeenCalled());
  const [src, width, height, marks] = renderAnnotatedPicture.mock.calls[0]!;
  expect([src, width, height]).toEqual([picture.src, 640, 480]);
  expect(marks).toEqual([{ tool: "rectangle", color: "blue", points: [{ x: 1, y: 2 }] }]);
  const file = props.onAddToChat.mock.calls[0]![0];
  expect(file.name).toBe("Example  a b.png");
  expect(file.type).toBe("image/png");
});

it("names a picture of an untitled page Page", async () => {
  const props = annotate("  ");
  draw();
  fireEvent.click(screen.getByRole("button", { name: "Add to chat" }));
  await waitFor(() => expect(props.onAddToChat).toHaveBeenCalled());
  expect(props.onAddToChat.mock.calls[0]![0].name).toBe("Page.png");
});

it("undoes and redoes marks", () => {
  annotate();
  const undo = screen.getByRole("button", { name: "Undo" }) as HTMLButtonElement;
  const redo = screen.getByRole("button", { name: "Redo" }) as HTMLButtonElement;
  expect(undo.disabled && redo.disabled).toBe(true);
  draw();
  draw();
  fireEvent.click(undo);
  expect(screen.getByRole("button", { name: "Draw, 1 marks" })).toBeTruthy();
  expect(redo.disabled).toBe(false);
  fireEvent.click(redo);
  expect(screen.getByRole("button", { name: "Draw, 2 marks" })).toBeTruthy();
  fireEvent.click(undo);
  draw();
  expect(redo.disabled).toBe(true);
});

it("says the picture couldn't be added and stays open", async () => {
  const props = annotate();
  props.onAddToChat.mockRejectedValueOnce(new Error("The chat is busy"));
  draw();
  fireEvent.click(screen.getByRole("button", { name: "Add to chat" }));
  await waitFor(() =>
    expect(notify).toHaveBeenCalledWith({ message: "The chat is busy", tone: "error" }),
  );
  expect(props.onClose).not.toHaveBeenCalled();
  renderAnnotatedPicture.mockRejectedValueOnce("broken");
  fireEvent.click(screen.getByRole("button", { name: "Add to chat" }));
  await waitFor(() =>
    expect(notify).toHaveBeenLastCalledWith({
      message: "The picture couldn't be added to the chat.",
      tone: "error",
    }),
  );
  fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
  expect(props.onClose).toHaveBeenCalled();
});
