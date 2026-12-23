import { describe, expect, it, vi } from "vitest";
import type { Folders } from "../../../../modules/folders";
import { accessFrom, inPages, photoSource, type PhotoAccess } from "@/places/phone/photo_source";

const photo = (n: number) => ({ id: `ph://${n}`, filename: `IMG_${n}.HEIC`, mediaType: "image", creationTime: n, modificationTime: 1 });

/** Photos with `count` pictures, giving them out as the package does. */
function photos(count: number, access: PhotoAccess = "all", more = {}) {
  const asked: { from: number; count: number; album?: string; only: string[] }[] = [];
  class Query {
    private now = { from: 0, count: 0, only: [] as string[] } as (typeof asked)[number];
    orderBy = () => this;
    offset = (from: number) => ((this.now.from = from), this);
    limit = (limit: number) => ((this.now.count = limit), this);
    eq = (field: string) => (this.now.only.push(field), this);
    album = ({ id }: { id: string }) => ((this.now.album = id), this);
    exeForMetadata = async () => {
      asked.push(this.now);
      return Array.from({ length: Math.max(0, Math.min(this.now.count, count - this.now.from)) }, (_, n) => photo(count - this.now.from - n));
    };
  }
  class Album {
    static getAlbumsMetadata = vi.fn(async () => [{ id: "A/L0/040", title: "Lisbon", type: "album" }]);
    constructor(readonly id: string) {}
  }
  class Asset {
    static delete = vi.fn(async (_: unknown) => {});
    constructor(readonly id: string) {}
  }
  const library = { Query, Album, Asset, AssetField: { CREATION_TIME: "creationTime", IS_FAVORITE: "isFavorite", MEDIA_TYPE: "mediaType" }, MediaType: { VIDEO: "video", IMAGE: "image" }, ...more };
  return { source: photoSource(library as never, {} as Folders, async () => access), asked, library };
}

describe("Photos", () => {
  it("reads 50,000 pictures in pages, newest first", async () => {
    const { source, asked } = photos(50_000);
    const all = await source.list("all");
    expect(all).toHaveLength(50_000);
    expect(all[0]).toMatchObject({ path: "ph://50000", name: "IMG_50000.HEIC", modifiedAt: 50_000, folder: false });
    expect(all.at(-1)!.path).toBe("ph://1");
    expect(asked.map(({ count }) => count)).toEqual([100, ...Array.from({ length: 50 }, () => 1000)]);
    expect(asked[1]!.from).toBe(100);
  });

  it("hands over the first pictures at once, and then longer lists, but not one for each page", async () => {
    const { source } = photos(50_000);
    const lengths: number[] = [];
    const all = await source.list("all", undefined, { arrived: (files) => lengths.push(files.length) });
    expect(lengths[0]).toBe(100);
    expect(lengths).toEqual([...lengths].sort((a, b) => a - b));
    expect(lengths.length).toBeLessThan(12);
    expect(all).toHaveLength(50_000);
  });

  it("hands over nothing more once it is stopped", async () => {
    const { source } = photos(5_000);
    const stop = new AbortController();
    const arrived = vi.fn(() => stop.abort());
    await expect(source.list("all", stop.signal, { arrived })).rejects.toMatchObject({ code: "stopped" });
    expect(arrived).toHaveBeenCalledOnce();
  });

  it("stops between pages", async () => {
    const stop = new AbortController();
    const next = vi.fn(async (from: number, count: number) => {
      if (from === 4) stop.abort();
      return Array.from({ length: count }, (_, n) => ({ id: String(from + n) }));
    });
    await expect(inPages(next, { first: 2, count: 2, signal: stop.signal })).rejects.toMatchObject({ code: "stopped" });
    expect(next).toHaveBeenCalledTimes(3);
  });

  it("shows a picture once when a new one pushes it to the next page", async () => {
    const pages = [["c", "b"], ["b", "a"], []];
    const items = await inPages(async () => pages.shift()!.map((id) => ({ id })), { first: 2, count: 2 });
    expect(items.map(({ id }) => id)).toEqual(["c", "b", "a"]);
  });

  it("shows albums as folders, and asks for an album by its id", async () => {
    const { source, asked } = photos(3);
    const shelves = await source.list("/");
    expect(shelves.map(({ name }) => name)).toEqual(["All photos", "Favorites", "Videos", "Lisbon"]);
    expect(shelves.every(({ folder, readOnly }) => folder && readOnly)).toBe(true);
    await source.list(shelves[3]!.path);
    expect(asked[0]!.album).toBe("A/L0/040");
  });

  it("doesn't ask for albums when only some pictures are allowed, because iOS refuses", async () => {
    const { source, library } = photos(3, "some");
    expect((await source.list("/")).map(({ name }) => name)).toEqual(["All photos", "Favorites", "Videos"]);
    expect(library.Album.getAlbumsMetadata).not.toHaveBeenCalled();
  });

  it("says what to do without access", async () => {
    await expect(photos(3, "unasked").source.list("all")).rejects.toMatchObject({ code: "photos_unasked" });
    await expect(photos(3, "denied").source.list("/")).rejects.toMatchObject({ code: "photos_denied", message: expect.stringContaining("Settings") });
  });

  it("treats a no to iOS's question as nothing deleted", async () => {
    const { source, library } = photos(3);
    const [picture] = await source.list("all");
    library.Asset.delete.mockRejectedValueOnce(new Error("The operation couldn’t be completed. (PHPhotosErrorDomain error 3072.)"));
    await expect(source.remove!([picture!])).rejects.toMatchObject({ code: "stopped", message: "Nothing was deleted." });
    await source.remove!([picture!, { ...picture!, path: "album/x", folder: true }]);
    expect(library.Asset.delete).toHaveBeenLastCalledWith([expect.objectContaining({ id: "ph://3" })]);
  });

  it("reads iOS's four answers", () => {
    expect(accessFrom({ status: "undetermined", accessPrivileges: "none" })).toBe("unasked");
    expect(accessFrom({ status: "granted", accessPrivileges: "limited" })).toBe("some");
    expect(accessFrom({ status: "granted", accessPrivileges: "all" })).toBe("all");
    expect(accessFrom({ status: "denied", accessPrivileges: "none" })).toBe("denied");
  });
});
