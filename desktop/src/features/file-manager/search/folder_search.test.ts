import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import type { FileEntry } from "@/features/file-access";
import { answer, invoke, refuse, resetNative, sent } from "@/features/file-manager/tests/native";

vi.mock("@/shared/platform/native_invoke", async () => ({
  invoke: (await import("@/features/file-manager/tests/native")).invoke,
}));
vi.mock(
  "@tauri-apps/api/webview",
  async () => (await import("@/features/file-manager/tests/native")).webview,
);
vi.mock("@/shared/platform/tauri", () => ({
  hasTauriInternals: () => true,
  safeTauriAssetUrl: (path: string) => path,
}));
import { useIndexSearch } from "@/features/file-manager/views/use_listing";

const entry = (path: string): FileEntry => ({
  name: path.split("/").pop() ?? path,
  path,
  kind: "file",
  size: 1,
  modifiedMs: 1,
  createdMs: 0,
  hidden: false,
});
const ready = { state: "ready" as const, files: 1 };
const drive = { kind: "disk" as const, path: "/Volumes/Backup" };

beforeEach(() => {
  resetNative();
  answer("files_search", []);
  answer("sources_search", []);
});

it("looks under a folder the index doesn't cover, and says when it stopped early", async () => {
  answer("op:files.search_folder", {
    entries: [entry("/Volumes/Backup/deep/plan.txt")],
    stopped: "time",
  });
  const { result } = renderHook(() => useIndexSearch(drive, " plan ", ready));
  await waitFor(() =>
    expect(result.current).toMatchObject({
      status: "ready",
      items: [{ id: "/Volumes/Backup/deep/plan.txt" }],
      partly: expect.stringMatching(/stopped looking/),
    }),
  );
  expect(sent("op:files.search_folder")).toEqual([
    { path: "/Volumes/Backup", query: "plan", narrow: null },
  ]);
});

it("keeps to the index in a folder it covers", async () => {
  answer("op:files.search_folder", null);
  answer("files_search", [entry("/Volumes/Backup/plan.txt")]);
  const { result } = renderHook(() => useIndexSearch(drive, "plan", ready));
  await waitFor(() => expect(result.current).toMatchObject({ status: "ready", partly: undefined }));
  expect(result.current).toMatchObject({ items: [{ id: "/Volumes/Backup/plan.txt" }] });
});

it("searches while there is no index, and filters the open folder when that can't run", async () => {
  const off = { state: "off" as const, files: 0 };
  answer("op:files.search_folder", { entries: [entry("/Volumes/Backup/b.txt")], stopped: null });
  const found = renderHook(() => useIndexSearch(drive, "b", off));
  await waitFor(() => expect(found.result.current).toMatchObject({ status: "ready" }));
  expect(sent("files_search")).toHaveLength(0);
  answer("op:files.search_folder", null);
  const filtered = renderHook(() => useIndexSearch(drive, "c", off));
  await waitFor(() => expect(filtered.result.current).toBeNull());
  refuse("op:files.search_folder", "It isn't there anymore.");
  const gone = renderHook(() => useIndexSearch(drive, "d", off));
  await waitFor(() =>
    expect(gone.result.current).toMatchObject({
      status: "failed",
      message: "It isn't there anymore.",
    }),
  );
});

it("stops the search under way as soon as another begins", async () => {
  answer("op:files.search_folder", () => new Promise(() => undefined));
  const { rerender, unmount } = renderHook(({ query }) => useIndexSearch(drive, query, ready), {
    initialProps: { query: "pl" },
  });
  await waitFor(() => expect(sent("op:files.search_folder")).toHaveLength(1));
  rerender({ query: "plan" });
  const [, first] = invoke.mock.calls.find(([, args]) => args?.name === "files.search_folder")!;
  expect(sent("files_cancel")).toEqual([{ opId: first?.opId }]);
  await waitFor(() => expect(sent("op:files.search_folder")).toHaveLength(2));
  act(() => unmount());
  expect(sent("files_cancel")).toHaveLength(2);
});

it("doesn't start over at every render while it narrows by date", async () => {
  answer("op:files.search_folder", { entries: [], stopped: null });
  const { result, rerender } = renderHook(
    ({ after }) => useIndexSearch(drive, "plan", ready, false, { modifiedAfter: after }),
    { initialProps: { after: 7_200_001 } },
  );
  await waitFor(() => expect(result.current?.status).toBe("ready"));
  rerender({ after: 7_200_900 });
  expect(result.current?.status).toBe("ready");
  expect(sent("op:files.search_folder")).toEqual([
    { path: "/Volumes/Backup", query: "plan", narrow: { modifiedAfter: 7_200_000 } },
  ]);
});
