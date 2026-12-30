import { waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { JobRow } from "@/features/file-access";
import { answer, emit, flush, resetNative, sent } from "@/features/file-manager/tests/native";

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

// The modules start over in every test, but what stands in for the app has to stay the same one.
import "@tauri-apps/api/webview";
import { canDoAgain, doAgain, readAgain, type Again } from "./transfer_again";
import { readHistory } from "./transfer_history";
import type { Transfer } from "./transfers";

const bring: Again = {
  kind: "bring",
  op: "move",
  from: { source: "drive", paths: ["a/x"] },
  into: { path: "/here" },
};
const transfer = (opId: string, more: Partial<Transfer> = {}): Transfer => ({
  opId,
  label: "Copying",
  queuedAt: Date.now(),
  state: "running",
  doneBytes: 0,
  totalBytes: 0,
  ...more,
});
const row = (id: string, more: Partial<JobRow> = {}): JobRow => ({
  id,
  kind: "sources.transfer",
  label: "Copying “x” from Drive",
  status: "running",
  priority: "normal",
  progress: { done: 1, total: 4, unit: "bytes" },
  error: null,
  createdAt: Date.now(),
  updatedAt: Date.now(),
  finishedAt: null,
  ...more,
});

/** The device's settings, which outlive a restart. */
let saved: { revision: number; state: unknown };

/** Misty as it is after it was closed and opened again. */
async function opened(rows: JobRow[] = []) {
  localStorage.clear();
  vi.resetModules();
  answer("jobs_list", rows);
  const { useTransfers, watchTransfers } = await import("./transfers");
  watchTransfers();
  await flush();
  await flush();
  return {
    list: () => useTransfers.getState().order.map((id) => useTransfers.getState().byId[id]),
    ...useTransfers.getState(),
  };
}

beforeEach(() => {
  resetNative();
  saved = { revision: 0, state: null };
  answer("settings_session_state", ({ scope }: Record<string, unknown>) =>
    scope === "files-transfers" ? { ...saved } : { revision: 0, state: null },
  );
  answer("settings_session_commit", ({ scope, revision, document }: Record<string, unknown>) => {
    if (scope !== "files-transfers") return;
    if (revision !== saved.revision) throw new Error("SETTINGS_REVISION_CONFLICT");
    saved = { revision: saved.revision + 1, state: structuredClone(document) };
  });
});

describe("transfers after a restart", () => {
  it("lists what was done before, newest first", async () => {
    const before = await opened();
    before.add(transfer("copy", { queuedAt: Date.now() - 20, from: "a/x", to: "/here", items: 1 }));
    before.add(transfer("zip", { queuedAt: Date.now() - 10, label: "Compressing" }));
    before.add(transfer("gone", { queuedAt: Date.now(), label: "Deleting", noRetry: true }));
    before.update("copy", { state: "failed", error: "It can't be reached.", endedAt: Date.now() });
    before.update("zip", { state: "done", endedAt: Date.now() });
    before.update("gone", { state: "cancelled", endedAt: Date.now() });
    await waitFor(() => expect(JSON.stringify(saved.state)).toContain("cancelled"));
    const after = await opened();
    expect(after.list()).toMatchObject([
      { opId: "gone", state: "cancelled", label: "Deleting" },
      { opId: "zip", state: "done" },
      { opId: "copy", state: "failed", error: "It can't be reached.", from: "a/x", to: "/here" },
    ]);
    expect(after.list()[0].again).toBeUndefined();
  });

  it("says when Misty closed before the work was over, and keeps what it takes to do it again", async () => {
    const before = await opened();
    before.add(
      transfer("zip", { label: "Compressing", again: { kind: "compress", paths: ["/a"] } }),
    );
    await waitFor(() => expect(saved.state).toBeTruthy());
    const again = { state: "failed", error: "Misty closed before this finished." };
    expect((await opened()).list()).toMatchObject([
      { opId: "zip", ...again, again: { kind: "compress", paths: ["/a"] } },
    ]);
    await waitFor(() => expect(JSON.stringify(saved.state)).toContain(again.error));
    expect((await opened()).list()).toMatchObject([again]);
  });

  it("follows a copy that the queue went on with", async () => {
    const before = await opened();
    before.add(transfer("op", { from: "a/x", to: "/here", again: bring }));
    before.update("op", { jobId: "job" });
    await waitFor(() => expect(JSON.stringify(saved.state)).toContain("job"));
    const after = await opened([row("job")]);
    expect(after.list()).toMatchObject([
      { opId: "job", jobId: "job", state: "running", totalBytes: 4, to: "/here", again: bring },
    ]);
    emit("files://progress", {
      opId: "job",
      jobId: "job",
      label: "Copying",
      status: "failed",
      error: "No room",
      doneBytes: 2,
      totalBytes: 4,
    });
    expect(after.list()).toMatchObject([{ state: "failed", error: "No room" }]);
    await waitFor(() => expect(JSON.stringify(saved.state)).toContain("No room"));
  });

  it("knows how a copy ended while no window was open", async () => {
    const before = await opened();
    before.add(transfer("op", { jobId: "job", again: bring }));
    await waitFor(() => expect(saved.state).toBeTruthy());
    const output = { created: [], failed: [{ path: "a/x", error: "It changed." }] };
    const after = await opened([row("job", { status: "completed", output })]);
    expect(after.list()).toMatchObject([{ state: "failed", error: "It changed.", again: bring }]);
  });

  it("clears the finished ones for good", async () => {
    const before = await opened();
    before.add(transfer("zip", { state: "done" }));
    before.add(transfer("copy", { jobId: "job" }));
    before.clearFinished();
    await waitFor(() => expect(JSON.stringify(saved.state)).toContain("job"));
    expect(JSON.stringify(saved.state)).not.toContain("zip");
    expect((await opened([row("job")])).list()).toMatchObject([{ jobId: "job" }]);
  });
});

describe("what is kept", () => {
  it("is a week, two hundred transfers and only so many paths", () => {
    const now = Date.now();
    const old = transfer("old", { state: "done", queuedAt: now - 8 * 24 * 60 * 60 * 1000 });
    expect(readHistory([old, transfer("new"), { opId: 1 }, null])).toMatchObject([{ opId: "new" }]);
    const many = Array.from({ length: 210 }, (_, index) => transfer(`t${index}`));
    expect(readHistory(many)).toHaveLength(200);
    expect(readHistory("nothing")).toEqual([]);
    const paths = Array.from({ length: 4000 }, (_, index) => `/a/${index}`);
    const big = ["first", "second"].map((opId) =>
      transfer(opId, { again: { kind: "compress", paths } }),
    );
    const [first, second] = readHistory(big);
    expect(first.again).toBeDefined();
    expect(second.again).toBeUndefined();
  });

  it("reads only what it knows how to do", () => {
    for (const again of [
      bring,
      { kind: "compress", paths: ["/a"] },
      { kind: "extract", path: "/a.zip" },
      { kind: "extract", path: "/a.zip", items: ["b"] },
      { kind: "export", from: { kind: "place", source: "s", path: "p" }, name: "p", to: "/out" },
    ])
      expect(readAgain(structuredClone(again))).toEqual(again);
    for (const other of [
      null,
      { kind: "delete", paths: ["/a"] },
      { kind: "compress", paths: [] },
      { ...bring, op: "delete" },
      { ...bring, into: { device: "studio", path: "/x" } },
    ])
      expect(readAgain(other)).toBeUndefined();
  });
});

describe("trying again", () => {
  it("needs the places it is about", () => {
    const drive = { id: "drive" } as never;
    expect(canDoAgain(bring, [drive])).toBe(true);
    expect(canDoAgain(bring, [])).toBe(false);
    expect(canDoAgain({ kind: "compress", paths: ["/a"] }, [])).toBe(true);
  });

  it("starts each kind from the beginning", async () => {
    const actions = {
      bring: vi.fn(async () => undefined),
      compressPaths: vi.fn(async () => undefined),
      extractPath: vi.fn(async () => undefined),
      extractSome: vi.fn(async () => undefined),
      exportAgain: vi.fn(async () => undefined),
    };
    const from = { kind: "disk", path: "/a" } as const;
    for (const again of [
      bring,
      { kind: "compress", paths: ["/a"] },
      { kind: "extract", path: "/a.zip" },
      { kind: "extract", path: "/a.zip", items: ["b"] },
      { kind: "export", from, name: "a", to: "/out" },
    ] as Again[])
      await doAgain(again, actions as never);
    expect(actions.bring).toHaveBeenCalledWith("move", bring.from, bring.into);
    expect(actions.compressPaths).toHaveBeenCalledWith(["/a"]);
    expect(actions.extractPath).toHaveBeenCalledWith("/a.zip");
    expect(actions.extractSome).toHaveBeenCalledWith("/a.zip", ["b"]);
    expect(actions.exportAgain).toHaveBeenCalledWith(from, "a", "/out");
    expect(sent("files_transfer")).toEqual([]);
  });
});
