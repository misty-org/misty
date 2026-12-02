import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import type * as ExploreIndexModule from "./explore_index";
import type * as ExploreViewModule from "./explore_view";

const state = vi.hoisted(() => ({
  shard: { data: undefined, error: undefined, loading: false, reload: vi.fn() } as {
    data?: { items: unknown[] };
    error?: unknown;
    loading: boolean;
    reload: ReturnType<typeof vi.fn>;
  },
  search: { hits: undefined, error: undefined, retry: vi.fn() } as {
    hits?: Record<string, unknown[]>;
    error?: unknown;
    retry: ReturnType<typeof vi.fn>;
  },
  searched: [] as Array<[string, unknown]>,
  open: vi.fn(),
}));

vi.mock("./explore_index", async (load) => ({
  ...(await load<typeof ExploreIndexModule>()),
  useCategoryShard: () => state.shard,
  useListingSearch: (query: string, options: unknown) => {
    state.searched.push([query, options]);
    return state.search;
  },
}));
vi.mock("./explore_view", async (load) => ({
  ...(await load<typeof ExploreViewModule>()),
  useExploreNav: () => ({ open: state.open, go: vi.fn(), close: vi.fn(), back: vi.fn() }),
}));
vi.mock("./ListingRows", () => ({
  ListingLogo: () => null,
  useListingAction: () => ({ action: null, has: false }),
  ActionButton: () => null,
}));

import { ListingList } from "./ListingList";

const entries = [
  { id: "a", name: "Alpha skill", maker: "acme", description: "First", rank: 10 },
  { id: "b", name: "Beta skill", maker: "zeta", description: "Second", rank: 500 },
];

const show = (props: Partial<Parameters<typeof ListingList>[0]> = {}) =>
  render(
    <TooltipProvider>
      <ListingList
        kind="skills"
        category={null}
        query="sk"
        sort={"popular" as never}
        facet="all"
        layout="list"
        {...props}
      />
    </TooltipProvider>,
  );

beforeEach(() => {
  vi.clearAllMocks();
  state.shard = { data: undefined, error: undefined, loading: false, reload: vi.fn() };
  state.search = { hits: undefined, error: undefined, retry: vi.fn() };
  state.searched.length = 0;
});
afterEach(cleanup);

it("searches every skill when no category is picked, and lists what it finds", () => {
  state.search.hits = { skills: entries };
  show();
  expect(state.searched[0]).toEqual(["sk", { kind: "skills", limit: 2000 }]);
  expect(screen.getByText("Alpha skill")).toBeTruthy();
  fireEvent.click(screen.getByText("Beta skill"));
  expect(state.open).toHaveBeenCalledWith({ kind: "skills", entry: entries[1] });
});

it("lists one category's shard, ignoring the search", () => {
  state.shard.data = { items: entries };
  show({ category: "writing", layout: "grid" });
  expect(state.searched[0]![0]).toBe("");
  expect(screen.getByText("Alpha skill")).toBeTruthy();
});

it("says a filter left nothing, keeping only remote servers for the remote filter", () => {
  state.search.hits = { mcps: [{ id: "m", name: "Local", maker: "x", package: {} }] };
  show({ kind: "mcps", facet: "remote" });
  expect(screen.getByText("Nothing matches these filters")).toBeTruthy();
});

it("offers to try again when a category fails, and when the search fails", () => {
  state.shard.error = new Error("network down");
  show({ category: "writing" });
  fireEvent.click(screen.getByRole("button", { name: "Try again" }));
  expect(state.shard.reload).toHaveBeenCalled();
  cleanup();
  state.search.error = new Error("bad index");
  show();
  fireEvent.click(screen.getByRole("button", { name: "Try again" }));
  expect(state.search.retry).toHaveBeenCalled();
});

it("waits for a category still loading rather than calling it failed", () => {
  state.shard = { data: undefined, error: new Error("old"), loading: true, reload: vi.fn() };
  show({ category: "writing" });
  expect(screen.queryByRole("button", { name: "Try again" })).toBeNull();
  expect(screen.queryByText("Nothing matches these filters")).toBeNull();
});
