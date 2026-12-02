import { cleanup, renderHook } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";

const api = vi.hoisted(() => ({
  setSpacePicture: vi.fn(async () => ({ avatar_version: 4 })),
  spacePicture: vi.fn(async () => null),
}));
const editor = vi.hoisted(() => ({
  options: null as null | {
    title: string;
    uploadPicture: (png: Blob, url: string) => Promise<void>;
    saveOutline: (outline: string | null) => Promise<void>;
    showOutline: (outline: string | null) => void;
  },
}));

vi.mock("@/features/spaces/api/api", async (original) => ({
  ...(await original<object>()),
  spacesAPI: api,
}));
vi.mock("@/shared/hooks/UsePictureEditor", () => ({
  usePictureEditor: (options: typeof editor.options) => {
    editor.options = options;
    return { open: vi.fn(), dialog: null };
  },
}));

import { useGroupPictureEditor } from "./UseGroupPictureEditor";

afterEach(cleanup);

it("uploads a group's new picture and says when it is saved", async () => {
  const onSaved = vi.fn();
  renderHook(() => useGroupPictureEditor("group-1", 3, onSaved));
  expect(editor.options?.title).toBe("Edit group picture");
  await editor.options!.uploadPicture(new Blob(["x"]), "blob:pic");
  expect(api.setSpacePicture).toHaveBeenCalledWith("group-1", expect.any(Blob));
  expect(onSaved).toHaveBeenCalled();
  await expect(editor.options!.saveOutline("#fff")).resolves.toBeUndefined();
  expect(editor.options!.showOutline("#fff")).toBeUndefined();
});
