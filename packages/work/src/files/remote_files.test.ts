import { beforeEach, expect, it, vi } from "vitest";
import { canonicalJsonStringify } from "../host/canonical_json";
import { setHostTransport } from "../host/host_requests";
import {
  askedInVain,
  asRemoteFilesError,
  mostArgumentBytes,
  readComputerAnswer,
  RemoteFilesError,
  remoteFilesMessage,
  remoteDuplicate,
  remoteFind,
  remoteFolderSize,
  remoteReadHead,
  remoteReceive,
  remoteTransfer,
  remoteTrash,
  splitArguments,
} from "./remote_files";

const request = vi.fn<(host: string, op: string, args?: Record<string, unknown>) => unknown>();

beforeEach(() => {
  request.mockReset();
  setHostTransport(() => ({
    request: async <T>(host: string, op: string, args?: Record<string, unknown>) =>
      (await request(host, op, args)) as T,
    stream: () => Promise.reject(new Error("not used")),
  }));
});

it("says what each code in the contract means, with the computer's name", () => {
  const said = [
    "asleep",
    "gone",
    "off",
    "app_closed",
    "files_off",
    "device_waiting",
    "device_refused",
    "two_factor_required",
    "timeout",
  ].map((code) => remoteFilesMessage(code, "Studio Mac"));
  expect(said).toEqual([
    "Studio Mac is asleep or offline.",
    "Studio Mac is asleep or offline.",
    "Remote control is off on Studio Mac. Turn it on in its Settings.",
    "Open Misty on Studio Mac.",
    "Files is off on Studio Mac. Turn it on in its Settings, under Files.",
    "Say yes on Studio Mac to open its files here.",
    "Studio Mac doesn't let this device open its files. You can change that in its Settings, under Files.",
    "Turn on two-factor authentication to reach your other computers' files.",
    "Studio Mac didn't answer.",
  ]);
});

it("keeps the computer's own words for anything else", () => {
  expect(remoteFilesMessage("failed", "Studio Mac", "The disk is full.")).toBe("The disk is full.");
  expect(remoteFilesMessage("odd_code", "Studio Mac", "odd_code")).toBe(
    "Studio Mac couldn't do that. Try again.",
  );
  expect(remoteFilesMessage("toString", "Studio Mac")).toBe(
    "Studio Mac couldn't do that. Try again.",
  );
});

it("splits a long list of paths so every request stays small, and keeps their order", async () => {
  const paths = Array.from(
    { length: 400 },
    (_, index) => `/Users/ana/Große Ordner/雪の写真/IMG "${index}".jpg`,
  );
  request.mockImplementation((_host, _op, args) => ({
    trashed: (args?.paths as string[]).map((id) => ({ id })),
    failed: [],
  }));
  const { trashed } = await remoteTrash("mac", paths);
  expect(trashed.map(({ id }) => id)).toEqual(paths);
  expect(request.mock.calls.length).toBeGreaterThan(1);
  for (const [, op, args] of request.mock.calls) {
    expect(op).toBe("files.trash");
    const bytes = new TextEncoder().encode(canonicalJsonStringify(args)).length;
    expect(bytes).toBeLessThan(mostArgumentBytes);
  }
});

it("leaves room for the other arguments, and sends a very long path on its own", () => {
  const into = `/${"d".repeat(3000)}`;
  const parts = splitArguments(["/a", `/${"x".repeat(7000)}`, "/b", "/c"], { into });
  expect(parts.map((part) => part.length)).toEqual([1, 1, 2]);
  expect(splitArguments([], {})).toEqual([]);
});

it("starts jobs that copy or move inside a computer", async () => {
  request.mockResolvedValue({ jobs: ["j1", "j2"] });
  const how = { into: "/Users/ana/New", move: true, conflict: "keep_both" as const };
  await expect(remoteTransfer("mac", ["/a", "/b"], how)).resolves.toEqual({
    jobs: ["j1", "j2"],
  });
  expect(request.mock.calls).toEqual([["mac", "files.transfer", { ...how, paths: ["/a", "/b"] }]]);
});

it("tells what went to the Trash beside what stayed, and throws only when nothing went", async () => {
  const failed = [{ path: "/b", error: "It is locked." }];
  request.mockResolvedValue({ trashed: [{ id: "1" }], failed });
  await expect(remoteTrash("mac", ["/a", "/b"])).resolves.toMatchObject({
    trashed: [{ id: "1" }],
    failed,
  });
  request.mockResolvedValue({ trashed: [], failed });
  await expect(remoteTrash("mac", ["/b"])).rejects.toMatchObject({ message: "It is locked." });
  request.mockResolvedValue({ created: [], failed });
  await expect(remoteDuplicate("mac", ["/b"])).rejects.toMatchObject({ message: "It is locked." });
});

it("asks for each item with a mark by itself, and keeps what went when a later one gets no answer", async () => {
  request
    .mockResolvedValueOnce({ trashed: [{ id: "1" }], failed: [] })
    .mockRejectedValueOnce(new RemoteFilesError("timeout"));
  const marks = new Map([
    ["/a", "m1"],
    ["/b", null],
  ]);
  await expect(remoteTrash("mac", ["/a", "/b"], marks)).resolves.toMatchObject({
    trashed: [{ id: "1" }],
    error: { code: "timeout", unsure: true },
  });
  expect(request.mock.calls.map(([, , args]) => args)).toEqual([
    { paths: ["/a"], mark: "m1" },
    { paths: ["/b"], mark: null },
  ]);
});

it("waits for work that takes long, and says when nobody knows what came of it", async () => {
  vi.useFakeTimers();
  const working = { stillWorking: "w1" };
  request
    .mockResolvedValueOnce(working)
    .mockResolvedValueOnce(working)
    .mockRejectedValueOnce(new RemoteFilesError("gone"))
    .mockResolvedValueOnce({ bytes: 5, items: 1 });
  const size = expect(remoteFolderSize("mac", "/a")).resolves.toEqual({ bytes: 5, items: 1 });
  await vi.advanceTimersByTimeAsync(10_000);
  await size;
  expect(request).toHaveBeenLastCalledWith("mac", "app.wait", { id: "w1" });

  request.mockResolvedValueOnce(working).mockRejectedValueOnce(new RemoteFilesError("not_found"));
  await expect(remoteFolderSize("mac", "/a")).rejects.toMatchObject({ code: "lost", unsure: true });
  vi.useRealTimers();
});

it("knows which requests may have been done without an answer", () => {
  expect(askedInVain(new RemoteFilesError("timeout", "", "mac"))).toMatchObject({
    code: "timeout",
    computer: "mac",
    unsure: true,
  });
  expect(askedInVain(new RemoteFilesError("asleep")).unsure).toBe(false);
  const lost = new RemoteFilesError("connection", "", undefined, true);
  expect(asRemoteFilesError(lost, "mac")).toMatchObject({ computer: "mac", unsure: true });
});

it("sends the inputs the computer expects", async () => {
  request.mockResolvedValue({});
  await remoteReadHead("mac", "/a.txt", 9_000_000);
  await remoteFind("mac", "tax", 100);
  await remoteReceive(
    "mac",
    "t1",
    "/in",
    { name: "a.txt", folder: false, size: 3, modified_ms: 7 },
    "replace",
  );
  expect(request.mock.calls).toEqual([
    ["mac", "files.read_head", { path: "/a.txt", limit: 262_144 }],
    ["mac", "files.find", { query: "tax", limit: 100 }],
    [
      "mac",
      "files.receive",
      {
        transfer: "t1",
        into: "/in",
        name: "a.txt",
        folder: false,
        size: 3,
        modified_ms: 7,
        conflict: "replace",
      },
    ],
  ]);
});

it("reads an answer and keeps a refusal's code and computer", async () => {
  expect(readComputerAnswer({ ok: true, result: { home: "/Users/ana" } })).toEqual({
    home: "/Users/ana",
  });
  const refusal = { ok: false, error: { code: "files_off", message: "Files is off." } };
  expect(() => readComputerAnswer(refusal)).toThrow(RemoteFilesError);
  expect(() => readComputerAnswer(null)).toThrow(RemoteFilesError);
  request.mockImplementation(() => readComputerAnswer(refusal));
  await expect(remoteTrash("mac", ["/a"])).rejects.toMatchObject({
    code: "files_off",
    message: "Files is off.",
    computer: "mac",
  });
});
