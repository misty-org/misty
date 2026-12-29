import { beforeEach, expect, it, vi } from "vitest";
import type { ServerWizardDone, ServerWizardEvent } from "./server_wizard";

const mocks = vi.hoisted(() => ({
  send: undefined as ((event: unknown) => void) | undefined,
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (_name: string, handle: (event: { payload: unknown }) => void) => {
    mocks.send = (payload) => handle({ payload });
    return () => undefined;
  }),
}));

import { useServerActionStore } from "./use_server_action_store";

const address = "root@203.0.113.5";
const event = (part: Partial<ServerWizardEvent>): ServerWizardEvent => ({
  address,
  action: "install",
  step: "docker",
  line: null,
  done: false,
  ok: true,
  ...part,
});
const done: ServerWizardDone = {
  ok: true,
  problems: [],
  version: "1.4.0",
  url: "https://misty.example.com",
};
const run = () => useServerActionStore.getState().runs[address]!;

beforeEach(() => useServerActionStore.setState({ runs: {} }));

it("shows each part of an install as the server reports it", async () => {
  let end!: (result: ServerWizardDone) => void;
  const started = useServerActionStore
    .getState()
    .start(address, "install", () => new Promise((resolve) => (end = resolve)));
  await vi.waitFor(() => expect(end).toBeTypeOf("function"));
  mocks.send!(event({ line: "Pulling" }));
  expect(run()).toMatchObject({
    running: true,
    lines: ["Pulling"],
    stages: [{ id: "docker", state: "working" }],
  });
  mocks.send!(event({ done: true }));
  mocks.send!(event({ step: "start", line: "Starting" }));
  // Another server's lines stay with it.
  mocks.send!(event({ address: "root@203.0.113.9", line: "Elsewhere" }));
  end(done);
  await expect(started).resolves.toEqual(done);
  expect(run()).toMatchObject({
    running: false,
    lines: ["Pulling", "Starting"],
    stages: [
      { id: "docker", state: "done" },
      { id: "start", state: "done" },
    ],
  });
});

it("keeps the reason when it fails, and marks the part it stopped at", async () => {
  const work = async (): Promise<ServerWizardDone> => {
    mocks.send!(event({ line: "Pulling" }));
    throw "The server stopped answering.";
  };
  await expect(useServerActionStore.getState().start(address, "install", work)).resolves.toBeNull();
  expect(run()).toMatchObject({
    running: false,
    done: null,
    problems: [{ what: "The server stopped answering.", fix: "" }],
    stages: [{ id: "docker", state: "failed" }],
  });
});

it("does one thing at a time on a server", async () => {
  const work = vi.fn(() => new Promise<ServerWizardDone>(() => undefined));
  void useServerActionStore.getState().start(address, "backup", work);
  await expect(useServerActionStore.getState().start(address, "update", work)).resolves.toBeNull();
  expect(run().action).toBe("backup");
});
