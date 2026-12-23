import { act, cleanup, render } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { emit, flush, resetNative } from "./tests/native";

vi.mock("@/shared/platform/native_invoke", async () => ({
  invoke: (await import("./tests/native")).invoke,
}));
vi.mock("@tauri-apps/api/webview", async () => (await import("./tests/native")).webview);
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    innerSize: async () => ({ width: window.innerWidth * 2, height: window.innerHeight * 2 }),
    scaleFactor: async () => 2,
  }),
}));
vi.mock("@/shared/platform/desktop_os", () => ({ desktopOs: () => "macos" }));
vi.mock("@/shared/platform/tauri", () => ({
  hasTauriInternals: () => true,
  safeTauriAssetUrl: (path: string) => path,
}));

import { FinderDrop, targetAt } from "./FinderDrop";
import type { FilesPlace } from "./model";
import type { PaneAPI } from "./pane_context";
import { createBrowserStore } from "./store/browser_store";
import { createTabsStore, TabsContext } from "./store/tabs_store";

const at = { x: 10, y: 20 };
const drive = { kind: "source", source: "g", name: "Drive", path: "a", writable: true } as const;

function page(place: FilesPlace) {
  document.body.innerHTML = `
    <nav id="side">
      <div id="docs" data-collection-place='{"kind":"disk","path":"/docs"}'><b></b></div>
      <div id="recent" data-collection-place='{"kind":"recent"}'></div>
      <div id="pins" data-collection-place="pins"></div>
    </nav>
    <main id="area"><i id="blank"></i><p id="row"><b></b></p><div id="column"></div></main>
    <aside id="outside"></aside>`;
  const bring = vi.fn(async () => undefined);
  const tabs = createTabsStore({
    start: place,
    saved: null,
    makePane: (start) =>
      ({
        store: createBrowserStore(start),
        actions: { bring },
        area: { current: document.getElementById("area") },
      }) as unknown as PaneAPI,
  });
  const sidebar = document.getElementById("side");
  const point = (selector: string) => {
    document.elementFromPoint = () => document.querySelector(selector);
    return targetAt(at, tabs.getState(), sidebar);
  };
  return { tabs, bring, sidebar, point };
}
const mark = (id: string, name: string, value: string) =>
  document.getElementById(id)?.setAttribute(name, value);

beforeEach(resetNative);
afterEach(cleanup);

describe("what takes files from outside", () => {
  it("is a sidebar place, a folder, a column or the open folder", () => {
    const { point } = page({ kind: "disk", path: "/here" });
    expect(point("#docs b")).toMatchObject({ place: { kind: "disk", path: "/docs" } });
    expect(point("#recent")).toBeNull();
    expect(point("#pins")).toBeNull();
    expect(point("#outside")).toBeNull();
    expect(point("#blank")).toMatchObject({ place: { kind: "disk", path: "/here" } });
    mark("row", "data-collection-drop", "/here/folder");
    expect(point("#row b")).toMatchObject({ place: { kind: "disk", path: "/here/folder" } });
    mark("column", "data-collection-zone", "disk:/up");
    expect(point("#column")).toMatchObject({ place: { kind: "disk", path: "/up" } });
  });

  it("works in cloud folders and on other computers", () => {
    const cloud = page(drive);
    mark("row", "data-collection-drop", "g:a/b");
    expect(cloud.point("#row")?.place).toEqual({ ...drive, path: "a/b" });
    mark("column", "data-collection-zone", "source:g:a");
    expect(cloud.point("#column")?.place).toEqual(drive);
    const far = page({ kind: "computer", device: "studio", name: "Studio", path: "/x" });
    mark("row", "data-collection-drop", "computer:studio:/x/b");
    expect(far.point("#row")?.place).toMatchObject({ device: "studio", path: "/x/b" });
  });

  it("isn't a list that only gathers files", () => {
    expect(page({ kind: "recent" }).point("#blank")).toBeNull();
    expect(page({ ...drive, photos: true }).point("#blank")).toBeNull();
  });
});

describe("dropping", () => {
  const shown = async (place: FilesPlace) => {
    const made = page(place);
    made.point("#blank");
    render(
      <TabsContext.Provider value={made.tabs}>
        <FinderDrop sidebar={made.sidebar} />
      </TabsContext.Provider>,
    );
    await act(flush);
    return made;
  };
  const box = () => document.querySelector("[data-finder-drop]");
  const send = (event: string, payload: unknown = { position: at }) =>
    act(async () => {
      emit(`tauri://drag-${event}`, payload);
      await flush();
    });

  it("shows where files land while they are held, and copies them there", async () => {
    const { bring } = await shown({ kind: "disk", path: "/here" });
    await send("enter");
    expect(box()).toBeTruthy();
    await send("leave", null);
    expect(box()).toBeNull();
    await send("over");
    await send("drop", { position: at, paths: ["/out/a", "/out/b"] });
    expect(box()).toBeNull();
    expect(bring).toHaveBeenCalledExactlyOnceWith(
      "copy",
      { device: null, paths: ["/out/a", "/out/b"] },
      { device: null, path: "/here" },
    );
  });

  it("leaves alone what is in that folder already", async () => {
    const { bring } = await shown({ kind: "disk", path: "/here" });
    await send("drop", { position: at, paths: ["/here/a"] });
    expect(bring).not.toHaveBeenCalled();
    await send("drop", { position: at, paths: ["/here/a", "/out/b"] });
    expect(bring).toHaveBeenCalledWith(
      "copy",
      { device: null, paths: ["/out/b"] },
      { device: null, path: "/here" },
    );
  });

  it("uploads into a cloud folder", async () => {
    const { bring } = await shown(drive);
    await send("drop", { position: at, paths: ["/out/a"] });
    expect(bring).toHaveBeenCalledWith(
      "copy",
      { device: null, paths: ["/out/a"] },
      { device: null, source: "g", path: "a" },
    );
  });
});
