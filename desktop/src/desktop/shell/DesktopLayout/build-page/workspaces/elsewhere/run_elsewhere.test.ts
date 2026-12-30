import { beforeEach, expect, it, vi } from "vitest";
import type * as Account from "@/features/account";

const relay = vi.hoisted(() => ({ request: vi.fn(), stream: vi.fn(), here: vi.fn() }));
vi.mock("@/features/account", async (original) => ({
  ...(await original<typeof Account>()),
  sendHostRequest: relay.request,
  openHostStream: relay.stream,
}));
vi.mock("@/features/agents", async (original) => ({
  ...(await original<object>()),
  sendToEngine: relay.here,
}));

import { Refused } from "@misty/work/host/refused";
import type { HostStreamHandlers } from "@misty/work/host/host_connection";
import { useRemoteDevicesStore } from "@/features/account";
import { useSessionRegistry } from "@/features/sessions";
import type { HostFile } from "@/features/remote-projects";
import { parseRemoteFolder } from "@misty/work/project/remote_folder";
import { runPrompt } from "@/desktop/shell/DesktopLayout/build-page/workspaces/run_prompt";
import { useWorkspaceStructuredSessionStore } from "@/desktop/shell/DesktopLayout/build-page/workspaces/workspace_structured_session_store";
import { answerElsewhere, followElsewhere, runElsewhere, stopElsewhere } from "./run_elsewhere";

const studio = {
  id: "mac",
  name: "Studio Mac",
  platform: "macos",
  online: true,
  remote_control: true,
  main: false,
  last_seen_at: "",
};
const folder = parseRemoteFolder("device:mac:/home/me/site")!;
const place = { folder, session: "sess_one" };
const item = (text: string) => ({
  type: "item_upserted",
  data: { id: "m1", threadId: "t", turnId: "r", ordinal: 0, type: "assistant_message", text },
});
const delta = (chunk: string) => ({
  type: "item_delta",
  data: { itemId: "m1", field: "text", chunk },
});
const terminal = (outcome = "completed") => ({
  type: "terminal",
  data: { outcome, threadId: "t", turnId: "r" },
});

/** The other computer. It remembers requests, as the real one does. */
function farSide() {
  const started = new Map<string, Record<string, unknown>>();
  const asked: { op: string; args: Record<string, unknown> }[] = [];
  const streams: { since: unknown; handlers: HostStreamHandlers<unknown> }[] = [];
  const host = {
    started,
    asked,
    streams,
    answer: async (_op: string, _args: Record<string, unknown>): Promise<unknown> => ({}),
    ops: () => asked.map(({ op }) => op),
  };
  relay.request.mockImplementation(async (_: string, op: string, args: Record<string, unknown>) => {
    asked.push({ op, args });
    if (op === "remote.turn.start") started.set(args.request_id as string, args);
    return host.answer(op, args);
  });
  relay.stream.mockImplementation(
    async (_: string, __: string, args: Record<string, unknown>, handlers) => {
      if (!started.has(args.run_id as string)) throw new Refused("No stream.", "no_stream");
      streams.push({ since: args.since, handlers });
      return { initial: { state: "found" }, streamId: "s", close: vi.fn() };
    },
  );
  return host;
}

const say = (host: ReturnType<typeof farSide>, seq: number, output: unknown) =>
  host.streams.at(-1)!.handlers.onData({ event: "run", seq, output });

const run = (onEvent = vi.fn()) =>
  runElsewhere({
    ...place,
    runId: "invocation_0123456789",
    engine: "claude",
    prompt: "Fix it",
    choices: async () => ({ mode: "accept-edits", model: "opus" }),
    onEvent,
  });

const online = (on: boolean) =>
  useRemoteDevicesStore.setState({ devices: [{ ...studio, online: on }], loaded: true });

beforeEach(() => {
  vi.useRealTimers();
  vi.resetAllMocks();
  online(true);
  useWorkspaceStructuredSessionStore.getState().resetAll();
  useSessionRegistry.setState({ sessionsById: {} });
});

it("runs a message there and shows the reply once", async () => {
  const host = farSide();
  const onEvent = vi.fn();
  const result = run(onEvent);
  await vi.waitFor(() => expect(host.streams).toHaveLength(1));
  expect(host.asked[0]).toMatchObject({
    op: "remote.turn.start",
    args: {
      project: true,
      session: "sess_one",
      run_id: "invocation_0123456789",
      request_id: "invocation_0123456789",
      provider: "claude",
      location: "/home/me/site",
      approval_policy: "accept-edits",
      model: "opus",
      prompt: "Fix it",
    },
  });
  say(host, 1, delta("All "));
  // The connection is lost, and what was said comes again with the rest.
  host.streams[0]!.handlers.onClose?.("disconnected");
  await vi.waitFor(() => expect(host.streams).toHaveLength(2));
  expect(host.streams[1]!.since).toBe(1);
  say(host, 1, delta("All "));
  say(host, 2, item("All done."));
  say(host, 3, terminal());
  await expect(result).resolves.toEqual({ text: "All done.", error: undefined });
  const said = onEvent.mock.calls.map(([event]) => event);
  expect(said.filter(({ type }) => type === "response.delta").map((e) => e.delta)).toEqual([
    "All ",
    "done.",
  ]);
  expect(said.at(-1)).toMatchObject({ type: "invocation.completed" });
});

it("asks again with the same request when no answer came", async () => {
  const host = farSide();
  let tries = 0;
  host.answer = async (op) => {
    if (op === "remote.turn.start" && ++tries === 1) {
      online(false);
      setTimeout(() => online(true), 20);
      throw new Refused("The computer disconnected.", "unavailable");
    }
    return { accepted: true };
  };
  const result = run();
  await vi.waitFor(() => expect(host.streams).toHaveLength(1));
  expect(tries).toBe(2);
  expect(host.started.size).toBe(1);
  say(host, 1, terminal());
  await result;
});

it("says that nothing was sent when the computer is offline", async () => {
  const host = farSide();
  online(false);
  await expect(run()).rejects.toThrow("Studio Mac is offline. Your message wasn’t sent.");
  expect(host.asked).toEqual([]);
});

it("passes on why the computer refused", async () => {
  const host = farSide();
  host.answer = async () => {
    throw new Refused("Sign in to Claude Code on this computer.", "provider_signed_out");
  };
  await expect(run()).rejects.toThrow("Sign in to Claude Code on Studio Mac.");
  expect(host.asked).toHaveLength(1);
});

it("sends a long message in parts", async () => {
  const host = farSide();
  const prompt = "long ".repeat(6_000);
  const result = runElsewhere({
    ...place,
    runId: "invocation_long",
    engine: "claude",
    prompt,
    choices: async () => ({}),
    onEvent: vi.fn(),
  });
  await vi.waitFor(() => expect(host.streams).toHaveLength(1));
  const parts = host.asked.filter(({ op }) => op === "project.part").map(({ args }) => args);
  expect(
    parts
      .sort((a, b) => +a.index! - +b.index!)
      .map((p) => p.chunk)
      .join(""),
  ).toBe(prompt);
  expect(host.started.get("invocation_long")).toMatchObject({
    prompt_transfer: parts[0]!.transfer_id,
    approval_policy: "supervised",
  });
  expect(host.started.get("invocation_long")).not.toHaveProperty("prompt");
  say(host, 1, terminal());
  await result;
});

it("sends files ahead of their message", async () => {
  const host = farSide();
  const content = "QUJD".repeat(1_100_000);
  const send = (files: HostFile[]) =>
    runElsewhere({
      ...place,
      runId: "invocation_files",
      engine: "claude",
      prompt: "Read it",
      files,
      choices: async () => ({}),
      onEvent: vi.fn(),
    });
  const file = {
    name: "report.pdf",
    mimeType: "application/pdf",
    dataUrl: `data:application/pdf;base64,${content}`,
  };
  await expect(send(Array.from({ length: 11 }, () => file))).rejects.toThrow("at most 10 files");
  await expect(send([file, file, file, file, file, file, file])).rejects.toThrow("20 MB together");
  expect(host.asked).toEqual([]);

  const result = send([file]);
  await vi.waitFor(() => expect(host.streams).toHaveLength(1), 10_000);
  const { files } = host.started.get("invocation_files") as {
    files: { name: string; mime: string; transfers: string[] }[];
  };
  expect(files).toMatchObject([{ name: "report.pdf", mime: "application/pdf" }]);
  expect(files[0]!.transfers).toHaveLength(2);
  const arrived = files[0]!.transfers.map((transfer) =>
    host.asked
      .filter(({ op, args }) => op === "project.part" && args.transfer_id === transfer)
      .sort((a, b) => Number(a.args.index) - Number(b.args.index))
      .map(({ args }) => args.chunk)
      .join(""),
  );
  expect(arrived.join("") === content).toBe(true);
  say(host, 1, terminal());
  await result;
});

it("stops a run that its computer was still starting", async () => {
  const host = farSide();
  let begin = (_: unknown) => {};
  host.answer = (op) =>
    op === "remote.turn.start" ? new Promise((resolve) => (begin = resolve)) : Promise.resolve({});
  const result = run();
  await vi.waitFor(() => expect(host.ops()).toEqual(["remote.turn.start"]));
  await stopElsewhere("invocation_0123456789");
  await expect(result).resolves.toMatchObject({ error: "Stopped." });
  expect(host.ops()).toEqual(["remote.turn.start"]);
  begin({ accepted: true });
  await vi.waitFor(() => expect(host.ops()).toEqual(["remote.turn.start", "turn.stop"]));
});

it("doesn’t say it stopped when the computer can’t be told", async () => {
  const host = farSide();
  const result = run();
  await vi.waitFor(() => expect(host.streams).toHaveLength(1));
  host.answer = async () => {
    throw new Refused("Away.", "unavailable");
  };
  await expect(stopElsewhere("invocation_0123456789")).rejects.toThrow("Studio Mac is offline.");
  say(host, 1, terminal("cancelled"));
  await expect(result).resolves.toMatchObject({ error: "Stopped." });
});

it("counts an answer that already arrived as given", async () => {
  const host = farSide();
  const result = run();
  await vi.waitFor(() => expect(host.streams).toHaveLength(1));
  host.answer = async () => {
    throw new Refused("Already answered.", "already_answered");
  };
  const answer = { kind: "approval", answer: { decision: "allow_once" } };
  await answerElsewhere("invocation_0123456789", "ask", answer);
  expect(host.asked.at(-1)).toMatchObject({
    op: "remote.turn.answer",
    args: { session: "sess_one", request_id: "ask", answer },
  });
  say(host, 1, terminal());
  await result;
  await expect(answerElsewhere("invocation_0123456789", "ask", answer)).rejects.toThrow("ended");
});

it("never sends a message again after a reload", async () => {
  const host = farSide();
  const result = await followElsewhere("invocation_lost", place, vi.fn(), vi.fn());
  expect(result.error).toBe("Studio Mac doesn’t have this message. Send it again.");
  expect(host.asked).toEqual([]);
});

it("continues an ordinary chat on another computer when linked here (M12)", async () => {
  farSide();
  relay.here.mockResolvedValue({ ok: true });
  useSessionRegistry.getState().upsertSession({
    sessionId: "sess_one",
    account: "me",
    workspaceId: "w",
    workspaceName: "Site",
    checkoutId: "",
    activeDeviceId: "device:mac",
    agentName: "Claude Code",
    provider: "claude",
    model: "",
    status: "idle",
    statusDetail: "",
  });
  const session = {
    conversationId: "sess_one",
    workspaceId: "w",
    title: "Site",
    account: "me",
    agentId: "a",
    engine: "claude",
    registrySessionId: "sess_one",
  };
  await expect(runPrompt({ ...session, folder: "/here" }, "Hi")).resolves.toMatchObject({
    ok: true,
  });
  expect(useSessionRegistry.getState().sessionsById["sess_one"]?.activeDeviceId).toBe("local");
  expect(relay.here).toHaveBeenCalledTimes(1);
  expect(relay.request).not.toHaveBeenCalled();
});
