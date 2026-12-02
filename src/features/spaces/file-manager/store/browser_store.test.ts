import { render, renderHook, screen } from "@testing-library/react";
import { createElement } from "react";
import { describe, expect, it } from "vitest";
import type { FilesPlace } from "@/features/spaces/file-manager/model";
import { noFilters } from "@/features/spaces/file-manager/search_filters";
import {
  BrowserStoreContext,
  createBrowserStore,
  useBrowser,
  useBrowserStore,
} from "./browser_store";

const home: FilesPlace = { kind: "disk", path: "/home" };
const docs: FilesPlace = { kind: "disk", path: "/home/docs" };
const pics: FilesPlace = { kind: "disk", path: "/home/pics" };
const order = ["a", "b", "c", "d", "e"];

describe("browser store history", () => {
  it("goes, goes back and forward, and drops forward history on a new step", () => {
    const store = createBrowserStore(home, true);
    const state = () => store.getState();
    state().setQuery("x");
    state().go(docs, { select: ["/home/docs/a"] });
    expect(state().place).toEqual(docs);
    expect(state().query).toBe("");
    expect([...state().selected]).toEqual(["/home/docs/a"]);
    state().back();
    expect(state().place).toEqual(home);
    expect(state().selected.size).toBe(0);
    state().back();
    expect(state().at).toBe(0);
    state().forward();
    expect(state().place).toEqual(docs);
    state().forward();
    expect(state().at).toBe(1);
    state().back();
    state().go(pics);
    expect(state().history).toEqual([home, pics]);
  });

  it("replaces the current step and keeps the column root when asked", () => {
    const store = createBrowserStore(home, true);
    store.getState().go(docs, { replace: true, root: true });
    expect(store.getState().history).toEqual([docs]);
    expect(store.getState().columnRoot).toEqual(docs);
  });

  it("only reselects when going where it already is", () => {
    const store = createBrowserStore(home, true);
    store.getState().go(home, { select: ["x"], root: true });
    expect(store.getState().history).toHaveLength(1);
    expect([...store.getState().selected]).toEqual(["x"]);
    store.getState().go(home);
    expect([...store.getState().selected]).toEqual(["x"]);
  });
});

describe("browser store selection", () => {
  it("extends with shift and toggles with the command key", () => {
    const store = createBrowserStore(home, true);
    const state = () => store.getState();
    state().pick("b", order);
    state().pick("d", order, { shiftKey: true });
    expect([...state().selected]).toEqual(["b", "c", "d"]);
    state().pick("a", order, { metaKey: true });
    expect(state().selected.has("a")).toBe(true);
    state().pick("a", order, { ctrlKey: true });
    expect(state().selected.has("a")).toBe(false);
    state().pick("e", order);
    expect([...state().selected]).toEqual(["e"]);
  });

  it("picks one at a time when it can't hold many", () => {
    const store = createBrowserStore(home, false);
    store.getState().select(["a", "b"]);
    expect([...store.getState().selected]).toEqual(["a"]);
    store.getState().pick("c", order, { shiftKey: true });
    expect([...store.getState().selected]).toEqual(["c"]);
    store.getState().selectAll(order);
    expect([...store.getState().selected]).toEqual(["c"]);
    store.getState().move(1, order, true);
    expect([...store.getState().selected]).toEqual(["d"]);
  });

  it("moves the lead with the arrows and extends from the anchor", () => {
    const store = createBrowserStore(home, true);
    const state = () => store.getState();
    state().move(1, [], false);
    expect(state().selected.size).toBe(0);
    state().move(1, order, false);
    expect([...state().selected]).toEqual(["a"]);
    state().move(-1, order, false);
    expect([...state().selected]).toEqual(["a"]);
    state().move(2, order, true);
    expect([...state().selected]).toEqual(["a", "b", "c"]);
    state().move(99, order, false);
    expect([...state().selected]).toEqual(["e"]);
    state().select([]);
    state().move(-1, order, false);
    expect([...state().selected]).toEqual(["e"]);
    state().selectAll(order);
    expect(state().selected.size).toBe(5);
  });

  it("keeps the other bits of state it holds", () => {
    const store = createBrowserStore(home, true);
    const state = () => store.getState();
    state().setFilters({ ...noFilters, kind: "video" });
    state().setCut(["a"]);
    state().setOp("op1");
    state().bump();
    state().editPath();
    expect(state().filters.kind).toBe("video");
    expect([...state().cut]).toEqual(["a"]);
    expect(state().opId).toBe("op1");
    expect(state().revision).toBe(1);
    expect(state().pathEdit).toBe(1);
    state().setQuick(null);
    expect(state().quick).toBeNull();
  });
});

describe("browser store context", () => {
  it("needs a pane around it", () => {
    expect(() => renderHook(() => useBrowserStore())).toThrow("Files needs its pane around it.");
  });

  it("reads the store from its pane", () => {
    const store = createBrowserStore(docs, true);
    function Where() {
      return createElement(
        "span",
        null,
        useBrowser((state) => placeLabel(state.place)),
      );
    }
    const placeLabel = (place: FilesPlace) => (place.kind === "disk" ? place.path : place.kind);
    render(createElement(BrowserStoreContext.Provider, { value: store }, createElement(Where)));
    expect(screen.getByText("/home/docs")).toBeTruthy();
  });
});
