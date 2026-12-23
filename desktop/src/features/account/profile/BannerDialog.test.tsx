import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type * as BannerPngModule from "@/shared/lib/banner_png";

const mocks = vi.hoisted(() => ({
  upload: vi.fn(),
  toPng: vi.fn(),
  bitmap: vi.fn(),
  close: vi.fn(),
}));

vi.mock("@/features/account/api/api", () => ({ accountAPI: { uploadBanner: mocks.upload } }));
vi.mock("@/shared/lib/banner_png", async (original) => ({
  ...(await original<typeof BannerPngModule>()),
  toBannerPng: mocks.toPng,
}));

import { MAX_PICTURE_BYTES } from "@/shared/lib/square_png";
import { useUserStore } from "@/features/account/sessions/use_user_store";
import { BannerDialog } from "./BannerDialog";

const flush = async () => {
  for (let i = 0; i < 3; i++) await act(() => new Promise((resolve) => setTimeout(resolve, 0)));
};
const file = new File(["png"], "sky.png", { type: "image/png", lastModified: 1 });

describe("changing the profile banner", () => {
  beforeEach(() => {
    for (const fn of Object.values(mocks)) fn.mockReset();
    mocks.bitmap.mockResolvedValue({ width: 1500, height: 1000, close: mocks.close });
    vi.stubGlobal("createImageBitmap", mocks.bitmap);
    URL.createObjectURL = vi.fn(() => "blob:sky");
    URL.revokeObjectURL = vi.fn();
    useUserStore.getState().setMe({ id: "u1", banner_version: 1 } as never);
  });
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  function show() {
    const onClose = vi.fn();
    const view = render(<BannerDialog file={file} onClose={onClose} />);
    return { onClose, ...view };
  }

  it("crops the picked picture, uploads the banner and closes", async () => {
    const { onClose } = show();
    const save = screen.getByRole("button", { name: "Save" }) as HTMLButtonElement;
    expect(save.disabled).toBe(true);
    await flush();
    expect(save.disabled).toBe(false);
    const png = new Blob(["png"]);
    mocks.toPng.mockResolvedValueOnce(png);
    mocks.upload.mockResolvedValueOnce({ banner_version: 2 });
    fireEvent.click(save);
    await flush();
    expect(mocks.toPng.mock.calls[0]![1]).toMatchObject({ x: 0, width: 1 });
    expect(mocks.upload).toHaveBeenCalledWith(png);
    expect(useUserStore.getState().me?.banner_version).toBe(2);
    expect(onClose).toHaveBeenCalled();
  });

  it("refuses a banner that comes out too large", async () => {
    const { onClose } = show();
    await flush();
    mocks.toPng.mockResolvedValueOnce({ size: MAX_PICTURE_BYTES + 1 });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await flush();
    expect(screen.getByText("That image is too large.")).toBeTruthy();
    expect(mocks.upload).not.toHaveBeenCalled();
    expect(onClose).not.toHaveBeenCalled();
  });

  it("says when the upload fails", async () => {
    show();
    await flush();
    mocks.toPng.mockResolvedValueOnce(new Blob(["x"]));
    mocks.upload.mockRejectedValueOnce("x");
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await flush();
    expect(screen.getByText("Your banner couldn't be changed.")).toBeTruthy();
  });

  it("says a picture that can't be read can't be used", async () => {
    mocks.bitmap.mockRejectedValueOnce(new Error("bad"));
    show();
    await flush();
    expect(screen.getByText("That image couldn't be read. Try a PNG, JPEG or WebP.")).toBeTruthy();
    expect((screen.getByRole("button", { name: "Save" }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("lets go of the picture when it closes", async () => {
    const { onClose, rerender } = show();
    await flush();
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(onClose).toHaveBeenCalled();
    rerender(<BannerDialog file={null} onClose={onClose} />);
    await flush();
    expect(mocks.close).toHaveBeenCalled();
    expect(URL.revokeObjectURL).toHaveBeenCalledWith("blob:sky");
  });
});
