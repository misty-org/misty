import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type * as UiModule from "@misty-ui/desktop";

const ui = vi.hoisted(() => ({
  notify: vi.fn(),
  dialog: undefined as
    | undefined
    | {
        onSave: (result: { picture: Blob | null; outline: string | null }) => Promise<void>;
        onChoose: () => Promise<File | undefined>;
        onClose: () => void;
        title?: string;
        accept: string;
      },
}));

vi.mock("@misty-ui/desktop", async (original) => ({
  ...(await original<typeof UiModule>()),
  notify: ui.notify,
  PictureEditorDialog: (props: NonNullable<typeof ui.dialog>) => {
    ui.dialog = props;
    return <div role="dialog" aria-label={props.title} />;
  },
}));

const picks = vi.hoisted(() => ({ pickFile: vi.fn() }));
vi.mock("@shared/lib/filePick", () => ({ pickFile: picks.pickFile }));

import { usePicturePreview } from "@shared/lib/picturePreviews";
import { MAX_PICTURE_BYTES } from "@shared/lib/squarePng";
import { usePictureEditor } from "./UsePictureEditor";

type Props = {
  uploadPicture: (png: Blob, url: string) => Promise<void>;
  saveOutline: (outline: string | null) => Promise<void>;
  showOutline: (outline: string | null) => void;
};

function Face(props: Props) {
  const editor = usePictureEditor({
    title: "Your picture",
    shape: "circle",
    previewKey: "me",
    src: null,
    outline: "#aabbcc",
    ...props,
  });
  const preview = usePicturePreview("me");
  return (
    <>
      <button type="button" onClick={editor.open}>
        Change picture
      </button>
      <span data-testid="preview">{preview ?? "none"}</span>
      {editor.dialog}
    </>
  );
}

const flush = async () => {
  for (let i = 0; i < 5; i++) await act(() => new Promise((resolve) => setTimeout(resolve, 0)));
};

describe("changing a face's picture", () => {
  beforeEach(() => {
    ui.notify.mockReset();
    ui.dialog = undefined;
    URL.createObjectURL = vi.fn(() => "blob:new");
    vi.stubGlobal("requestAnimationFrame", (done: () => void) => setTimeout(done, 0));
  });
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  async function open(props: Partial<Props> = {}) {
    const all = {
      uploadPicture: vi.fn(async () => undefined),
      saveOutline: vi.fn(async () => undefined),
      showOutline: vi.fn(),
      ...props,
    };
    render(<Face {...all} />);
    expect(screen.queryByRole("dialog")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Change picture" }));
    expect(await screen.findByRole("dialog", { name: "Your picture" })).toBeTruthy();
    return all;
  }

  it("shows the new picture at once, uploads it and then lets the saved one show", async () => {
    const props = await open();
    const png = new Blob(["png"], { type: "image/png" });
    await act(() => ui.dialog!.onSave({ picture: png, outline: "#aabbcc" }));
    expect(screen.getByTestId("preview").textContent).toBe("blob:new");
    await flush();
    expect(props.uploadPicture).toHaveBeenCalledWith(png, "blob:new");
    expect(props.saveOutline).not.toHaveBeenCalled();
    expect(screen.getByTestId("preview").textContent).toBe("none");
  });

  it("saves only the outline when the picture stays", async () => {
    const props = await open();
    await act(() => ui.dialog!.onSave({ picture: null, outline: null }));
    expect(props.showOutline).toHaveBeenCalledWith(null);
    await flush();
    expect(props.saveOutline).toHaveBeenCalledWith(null);
    expect(props.uploadPicture).not.toHaveBeenCalled();
  });

  it("puts everything back and says so when saving fails", async () => {
    const props = await open({
      saveOutline: vi.fn(async () => {
        throw new Error("The server is away.");
      }),
    });
    await act(() => ui.dialog!.onSave({ picture: new Blob(["png"]), outline: "#112233" }));
    await flush();
    expect(props.showOutline).toHaveBeenLastCalledWith("#aabbcc");
    expect(screen.getByTestId("preview").textContent).toBe("none");
    expect(ui.notify).toHaveBeenCalledWith({ message: "The server is away.", tone: "error" });
  });

  it("falls back to a plain line when the failure says nothing", async () => {
    await open({
      uploadPicture: vi.fn(async () => {
        throw "nope";
      }),
    });
    await act(() => ui.dialog!.onSave({ picture: new Blob(["png"]), outline: "#aabbcc" }));
    await flush();
    expect(ui.notify).toHaveBeenCalledWith({
      message: "The picture wasn't saved. Try again.",
      tone: "error",
    });
  });

  it("refuses a picture that is too large", async () => {
    const props = await open();
    const huge = { size: MAX_PICTURE_BYTES + 1 } as Blob;
    await expect(ui.dialog!.onSave({ picture: huge, outline: "#aabbcc" })).rejects.toThrow(
      "That image is too large.",
    );
    expect(props.uploadPicture).not.toHaveBeenCalled();
  });

  it("picks the new picture with Misty's own picker and closes", async () => {
    await open();
    picks.pickFile.mockResolvedValueOnce(undefined);
    await ui.dialog!.onChoose();
    expect(picks.pickFile).toHaveBeenCalledWith({
      title: "Choose a picture",
      accept: ui.dialog!.accept,
    });
    act(() => ui.dialog!.onClose());
    expect(screen.queryByRole("dialog")).toBeNull();
  });
});
