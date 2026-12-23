import { beforeEach, describe, expect, it, vi } from "vitest";

const host = vi.hoisted(() => ({ invoke: vi.fn() }));

vi.mock("@/shared/platform/native_invoke", () => ({ invoke: host.invoke }));

import { acceptList, pickFile, pickFiles, pickPaths } from "./file_pick";

describe("asking the person to pick files", () => {
  beforeEach(() => host.invoke.mockReset());

  it("reads the kinds a picker accepts, however they are written", () => {
    expect(acceptList(undefined)).toEqual([]);
    expect(acceptList("image/png, .JPG ,,")).toEqual(["image/png", ".jpg"]);
    expect(acceptList([" .PDF", ""])).toEqual([".pdf"]);
  });

  it("opens the system's dialog for paths", async () => {
    host.invoke.mockResolvedValueOnce(["/Users/ana/Work"]);
    await expect(pickPaths({ folders: true, start: "/Users/ana" })).resolves.toEqual([
      "/Users/ana/Work",
    ]);
    expect(host.invoke).toHaveBeenCalledWith("files_pick", {
      title: undefined,
      folders: true,
      multiple: false,
      accept: [],
      start: "/Users/ana",
    });
  });

  it("reads the files picked in the system's dialog", async () => {
    host.invoke
      .mockResolvedValueOnce(["/Users/ana/notes.md"])
      .mockResolvedValueOnce(new TextEncoder().encode("hi").buffer);
    const files = await pickFiles({ title: "Attach", multiple: true, accept: ".md" });
    expect(host.invoke).toHaveBeenNthCalledWith(1, "files_pick", {
      title: "Attach",
      folders: false,
      multiple: true,
      accept: [".md"],
      start: undefined,
    });
    expect(host.invoke).toHaveBeenNthCalledWith(2, "files_pick_read", {
      path: "/Users/ana/notes.md",
    });
    expect(files).toHaveLength(1);
    expect(files[0].name).toBe("notes.md");
    expect(files[0].type).toBe("text/markdown");
  });

  it("picks a single file, or nothing when the dialog is closed", async () => {
    host.invoke.mockResolvedValueOnce([]);
    await expect(pickFile({ title: "Choose a picture" })).resolves.toBeUndefined();
    expect(host.invoke).toHaveBeenCalledTimes(1);
  });
});
