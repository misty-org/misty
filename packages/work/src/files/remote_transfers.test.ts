import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { setHostTransport } from "../host/host_requests";
import { RemoteFilesError, type RemoteFileJob } from "./remote_files";
import {
  InsideTransfer,
  partBytes,
  sendBetween,
  sendFile,
  takeFile,
  type Carrier,
} from "./remote_transfers";

const request = vi.fn<(host: string, op: string, args: Record<string, unknown>) => unknown>();
const carrier = {
  start: vi.fn<Carrier["start"]>(),
  take: vi.fn<Carrier["take"]>(),
  send: vi.fn<Carrier["send"]>(),
  hash: vi.fn<Carrier["hash"]>(),
  end: vi.fn<Carrier["end"]>(),
} satisfies Carrier;

const job = (more: Partial<RemoteFileJob>): RemoteFileJob[] => [
  { id: "j1", state: "completed", done: 1, total: 1, ...more },
];
const asked = (op: string) => request.mock.calls.filter((call) => call[1] === op);
const failure = (code: string) => new RemoteFilesError(code);

beforeEach(() => {
  vi.useFakeTimers();
  request.mockReset();
  Object.values(carrier).forEach((act) => act.mockReset());
  carrier.start.mockResolvedValue("t1");
  carrier.send.mockResolvedValue();
  carrier.hash.mockResolvedValue("h");
  carrier.end.mockResolvedValue();
  setHostTransport(() => ({
    request: async <T>(host: string, op: string, args: Record<string, unknown> = {}) =>
      (await request(host, op, args)) as T,
    stream: () => Promise.reject(new Error("not used")),
  }));
});
afterEach(() => vi.useRealTimers());

const sends = (size: number) =>
  request.mockReturnValue({ name: "a.pdf", folder: false, size, modified_ms: 5 });

it("takes every part in order, checks the whole and ends the transfer", async () => {
  sends(partBytes + 10);
  carrier.take
    .mockResolvedValueOnce({ size: partBytes })
    .mockResolvedValueOnce({ size: 10, hash: "h" });
  const moved = vi.fn();
  await expect(takeFile(carrier, "mac", "/a.pdf", "file:///a", moved)).resolves.toMatchObject({
    name: "a.pdf",
  });
  expect(carrier.start).toHaveBeenCalledWith({ from: "mac" });
  expect(carrier.take.mock.calls.map(([part]) => [part.part, part.at])).toEqual([
    [0, 0],
    [1, partBytes],
  ]);
  expect(moved).toHaveBeenLastCalledWith(partBytes + 10, partBytes + 10);
  expect(carrier.end).toHaveBeenCalledWith("t1");
});

it("takes an empty file as one empty last part", async () => {
  sends(0);
  carrier.take.mockResolvedValue({ size: 0, hash: "h" });
  await expect(takeFile(carrier, "mac", "/a", "file:///a")).resolves.toMatchObject({ size: 0 });
});

it("asks again for a part that was lost, from the same byte", async () => {
  sends(4);
  carrier.take
    .mockRejectedValueOnce(failure("connection"))
    .mockRejectedValueOnce(failure("retry"))
    .mockResolvedValueOnce({ size: 4, hash: "h" });
  const taking = takeFile(carrier, "mac", "/a", "file:///a");
  await vi.advanceTimersByTimeAsync(5000);
  await taking;
  expect(carrier.take.mock.calls.map(([part]) => [part.part, part.at])).toEqual([
    [0, 0],
    [0, 0],
    [0, 0],
  ]);
});

it("refuses contents that aren't whole", async () => {
  sends(4);
  carrier.take.mockResolvedValue({ size: 4, hash: "other" });
  await expect(takeFile(carrier, "mac", "/a", "file:///a")).rejects.toMatchObject({
    code: "damaged",
  });
  carrier.take.mockResolvedValue({ size: 3, hash: "h" });
  await expect(takeFile(carrier, "mac", "/a", "file:///a")).rejects.toMatchObject({
    code: "damaged",
  });
});

it("stops at once and ends the transfer when the person stops it", async () => {
  sends(4);
  carrier.take.mockReturnValue(new Promise(() => undefined));
  const stop = new AbortController();
  const taking = takeFile(carrier, "mac", "/a", "file:///a", undefined, stop.signal);
  const refused = expect(taking).rejects.toMatchObject({ code: "stopped" });
  await vi.advanceTimersByTimeAsync(0);
  stop.abort();
  await refused;
  expect(carrier.end).toHaveBeenCalledWith("t1");
});

const file = { uri: "file:///b", name: "b.mov", size: partBytes + 1, modifiedMs: 9 };

it("sends the hash only with the last part, and answers with the path the computer gave", async () => {
  request.mockImplementation((_host, op) =>
    op === "files.receive" ? { job: "j1" } : job({ created: ["/in/b 2.mov"] }),
  );
  await expect(sendFile(carrier, "mac", file, "/in", "keep_both")).resolves.toBe("/in/b 2.mov");
  expect(carrier.start).toHaveBeenCalledWith({ to: "mac" });
  expect(carrier.send.mock.calls.map(([part]) => part)).toEqual([
    { transfer: "t1", part: 0, from: "file:///b", at: 0, size: partBytes },
    { transfer: "t1", part: 1, from: "file:///b", at: partBytes, size: 1, hash: "h" },
  ]);
  expect(asked("files.receive")[0]?.[2]).toMatchObject({ into: "/in", conflict: "keep_both" });
});

it("says why the computer ended a file that was being sent", async () => {
  request.mockImplementation((_host, op) =>
    op === "files.receive" ? { job: "j1" } : job({ state: "failed", error: "The disk is full." }),
  );
  carrier.send.mockRejectedValue(failure("stopped"));
  await expect(sendFile(carrier, "mac", file, "/in", "keep_both")).rejects.toMatchObject({
    message: "The disk is full.",
    computer: "mac",
  });
});

it("replaces a file only while it is what it should be, and says so when it isn't", async () => {
  const expected = { size: 3, modified_ms: 7 };
  const save = () =>
    sendFile(carrier, "mac", file, "/in", "replace", undefined, undefined, expected);
  const changed = job({ state: "failed", error: "It changed.", code: "changed" });
  const refusal = { code: "changed", computer: "mac", unsure: false };

  // The computer found out as the file was about to land.
  request.mockImplementation((_host, op) => (op === "files.receive" ? { job: "j1" } : changed));
  await expect(save()).rejects.toMatchObject(refusal);
  expect(asked("files.receive")[0]?.[2]).toMatchObject({ conflict: "replace", expected });

  // It ended the transfer because of that, so sending a part fails first.
  carrier.send.mockRejectedValue(failure("stopped"));
  await expect(save()).rejects.toMatchObject(refusal);

  // It refused as soon as it was asked, so nothing is sent.
  carrier.send.mockClear();
  request.mockRejectedValue(failure("changed"));
  await expect(save()).rejects.toMatchObject(refusal);
  expect(carrier.send).not.toHaveBeenCalled();
});

it("copies between two computers without the bytes coming here", async () => {
  request.mockImplementation((_host, op) => {
    if (op === "files.send") return { name: "Trip", folder: true, size: 0, modified_ms: 5 };
    return op === "files.receive" ? { job: "j1" } : job({ created: ["/in/Trip"] });
  });
  await expect(
    sendBetween(
      carrier,
      { computer: "mac", path: "/Trip" },
      { computer: "mini", into: "/in" },
      "keep_both",
    ),
  ).resolves.toBe("/in/Trip");
  expect(carrier.start).toHaveBeenCalledWith({ from: "mac", to: "mini" });
  expect(request.mock.calls.map(([host, op]) => [host, op])).toEqual([
    ["mac", "files.send"],
    ["mini", "files.receive"],
    ["mini", "files.jobs"],
  ]);
  expect(asked("files.receive")[0]?.[2]).toMatchObject({ name: "Trip", folder: true });
  expect(carrier.take).not.toHaveBeenCalled();
});

it("says why the computer that sends ended a copy", async () => {
  request.mockImplementation((host, op) => {
    if (op === "files.send")
      return { name: "Trip", folder: true, size: 0, modified_ms: 5, job: "s1" };
    if (op === "files.receive") return { job: "j1" };
    return host === "mac"
      ? job({ id: "s1", state: "failed", error: "Trip changed while it was sent." })
      : job({ state: "cancelled" });
  });
  await expect(
    sendBetween(
      carrier,
      { computer: "mac", path: "/Trip" },
      { computer: "mini", into: "/in" },
      "keep_both",
    ),
  ).rejects.toMatchObject({ message: "Trip changed while it was sent.", computer: "mac" });
});

it("doesn't know whether a file arrived once it lost sight of its job", async () => {
  request.mockImplementation((_host, op) => {
    if (op === "files.receive") return { job: "j1" };
    throw failure("connection");
  });
  const sending = sendFile(carrier, "mac", file, "/in", "keep_both");
  const refused = expect(sending).rejects.toMatchObject({ code: "connection", unsure: true });
  await vi.advanceTimersByTimeAsync(60_000);
  await refused;
});

const how = { into: "/in", move: false, conflict: "keep_both" as const };

it("follows a copy on one computer, and stops its job there when it is stopped", async () => {
  request.mockImplementation((_host, op) =>
    op === "files.transfer" ? { jobs: ["j1"] } : job({ state: "running", done: 3, total: 9 }),
  );
  const stop = new AbortController();
  const moved = vi.fn();
  const copying = new InsideTransfer("mac", ["/a"], how).go(moved, stop.signal);
  const refused = expect(copying).rejects.toMatchObject({ code: "stopped" });
  await vi.advanceTimersByTimeAsync(800);
  expect(moved).toHaveBeenLastCalledWith(3, 9);
  stop.abort();
  await refused;
  expect(asked("files.job_stop")).toEqual([["mac", "files.job_stop", { ids: ["j1"] }]]);
});

it("goes on with what didn't land, and never copies the rest again", async () => {
  const answers = [
    [
      ...job({ created: ["/in/a.txt"] }),
      ...job({ id: "j2", state: "failed", error: "No room left.", created: [] }),
      ...job({ id: "j3", created: ["/in/c 2.txt"] }),
    ],
    job({ created: ["/in/b.txt"] }),
  ];
  request.mockImplementation((_host, op, args) =>
    op === "files.transfer"
      ? { jobs: ["j1", "j2", "j3"].slice(0, (args.paths as string[]).length) }
      : answers.shift(),
  );
  const copy = new InsideTransfer("mac", ["/a.txt", "/b.txt", "/c.txt"], how);
  await expect(copy.go()).rejects.toMatchObject({ message: "No room left.", unsure: false });
  expect(copy.canGoOn).toBe(true);
  await expect(copy.go()).resolves.toEqual(["/in/a.txt", "/in/c 2.txt", "/in/b.txt"]);
  expect(asked("files.transfer").map(([, , args]) => args.paths)).toEqual([
    ["/a.txt", "/b.txt", "/c.txt"],
    ["/b.txt"],
  ]);
  expect(copy.canGoOn).toBe(false);
});

it("watches the same job again after losing sight of it", async () => {
  let away = true;
  request.mockImplementation((_host, op) => {
    if (op === "files.transfer") return { jobs: ["j1"] };
    if (away) throw failure("connection");
    return job({ created: ["/in/a"] });
  });
  const copy = new InsideTransfer("mac", ["/a"], how);
  const lost = expect(copy.go()).rejects.toMatchObject({ code: "connection" });
  await vi.advanceTimersByTimeAsync(60_000);
  await lost;
  expect(copy.canGoOn).toBe(true);
  away = false;
  await expect(copy.go()).resolves.toEqual(["/in/a"]);
  expect(asked("files.transfer")).toHaveLength(1);
});

it.each([
  ["the computer never said it began", () => Promise.reject(failure("timeout")), []],
  ["its job is unknown", () => ({ jobs: ["j1"] }), []],
  [
    "the computer doesn't say what landed",
    () => ({ jobs: ["j1"] }),
    job({ state: "failed", error: "Misty quit before this finished." }),
  ],
])("doesn't go on when %s", async (_why, start, jobs) => {
  request.mockImplementation((_host, op) => (op === "files.transfer" ? start() : jobs));
  const copy = new InsideTransfer("mac", ["/a"], how);
  await expect(copy.go()).rejects.toMatchObject({ unsure: true });
  expect(copy.canGoOn).toBe(false);
});

it("starts nothing new after a refusal, and goes on from there", async () => {
  const paths = Array.from({ length: 200 }, (_, index) => `/Photos/${"p".repeat(40)}${index}`);
  let asleep = true;
  const landed = new Map<string, string[]>();
  request.mockImplementation((_host, op, args) => {
    if (op === "files.jobs")
      return (args.ids as string[]).map((id) => ({
        ...job({ created: landed.get(id) })[0],
        id,
      }));
    if (asleep && landed.size > 0) throw failure("asleep");
    const jobs = (args.paths as string[]).map((path) => {
      const id = `j${landed.size + 1}`;
      landed.set(id, [path.replace("/Photos", "/in")]);
      return id;
    });
    return { jobs };
  });
  const copy = new InsideTransfer("mac", paths, how);
  await expect(copy.go()).rejects.toMatchObject({ code: "asleep", unsure: false });
  asleep = false;
  const created = await copy.go();
  expect(created).toHaveLength(200);
  expect(new Set(created).size).toBe(200);
});
