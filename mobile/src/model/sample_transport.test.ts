import { hostTransport, setHostTransport, type HostTransport } from "@misty/work/host/host_requests";
import { expect, test } from "vitest";
import { addSamples } from "./sample_transport";

/** Computers that only say who they are. */
const saying = (name: string): HostTransport => ({
  request: async <T>() => name as T,
  stream: () => Promise.reject(new Error("not used")),
});
const ask = (op: string) => hostTransport().request("mini", op);

test("the samples of every feature answer side by side, and a real transport replaces all of them", async () => {
  addSamples("", saying("app"));
  addSamples("files.", saying("places"));
  expect(await ask("files.list")).toBe("places");
  expect(await ask("workspace.files.list")).toBe("app");
  expect(await ask("terminal.open")).toBe("app");

  setHostTransport(() => saying("real"));
  addSamples("late.", saying("late"));
  for (const op of ["files.list", "workspace.files.list", "late.list"]) expect(await ask(op)).toBe("real");
});
