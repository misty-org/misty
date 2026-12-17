import { beforeEach, expect, it, vi } from "vitest";
import type { WorkflowRun } from "./hub_automation";
import { workflowOutput } from "./workflow_output";

const state = vi.hoisted(() => ({ list: vi.fn(), messages: vi.fn(), current: true }));
const request = vi.hoisted(() => vi.fn());
vi.mock("@/api/client/device_headers", () => ({ readDeviceHeaders: async () => ({}) }));
vi.mock("@/features/agents/spaces-gateway/spaces_gateway", () => ({
  spacesGateway: { get: () => ({ spaceRequest: request }) },
}));
vi.mock("@/features/agents", () => ({
  threadAPI: state,
  visibleConversationContent: (s: string) => s,
}));
vi.mock("./linked_thread", () => ({
  linkedOwner: () => ({}),
  currentLinkedOwner: () => state.current,
}));
vi.mock("@/features/app-windows", () => ({ onSpaceWindowSwitch: vi.fn() }));
vi.mock("@/features/spaces/api/api", () => ({ spaceRequest: vi.fn() }));

const channel = {
  id: "agent",
  space_id: "space",
  kind: "agent",
  audience: "single",
  created_by_user_id: "owner",
} as const;
const nonce = (n: number) => "auto_00000000-0000-4000-8000-00000000000" + n;
const run: WorkflowRun = {
  id: "workflow",
  space_id: "space",
  channel_id: "agent",
  target_device_id: "local",
  created_by: "owner",
  status: "queued",
  started_at: "now",
  workflow_id: "pair",
  workflow_name: "Pair",
  steps: [1, 1, 2].map((branch, i) => ({
    id: String(i),
    name: "Step " + i,
    branch,
    message: "same",
    thread_id: "t" + branch,
    queue_nonce: nonce(i),
    status: "queued",
    needs_review: i === 1,
    ...(i === 2 ? { output_join: ["<", "> ", "!"] } : {}),
  })),
};
const output = (data: WorkflowRun = run) => workflowOutput(data, "space", "owner", channel);
function pair(n: number) {
  const base = { thread_id: n < 2 ? "t1" : "t2", sender_user_id: "owner" };
  return [
    {
      ...base,
      seq: n * 2 + 1,
      id: "p" + n,
      kind: "person",
      client_nonce: nonce(n),
      body: { v: 1, text: "same" },
    },
    {
      ...base,
      seq: n * 2 + 2,
      id: "r" + n,
      kind: "agent",
      reply_to: "p" + n,
      runner_user_id: "owner",
      body: {
        v: 2,
        done: true,
        message: {
          role: "assistant",
          content: "value" + n,
          reasoning: "secret",
          state: "completed",
        },
      },
    },
  ];
}
const first = [...pair(0), ...pair(1)];
function threads(head = 4) {
  return {
    threads: ["t1", "t2"].map((id, i) => ({
      id,
      space_id: "space",
      conversation_id: "agent",
      maker_user_id: "owner",
      main: false,
      last_seq: i ? 6 : head,
    })),
  };
}
beforeEach(() => {
  state.list.mockReset();
  state.messages.mockReset();
  state.current = true;
  state.list.mockResolvedValue(threads());
  state.messages.mockImplementation((_s, _c, id) => ({ messages: id === "t1" ? first : pair(2) }));
});
it("collects only the last reply per branch once every step is verified", async () => {
  const reader = output()!;
  expect(state.list).not.toHaveBeenCalled();
  const signal = new AbortController().signal;
  await expect(reader.read(signal)).resolves.toBe("<value1> value2!");
  expect(state.messages).toHaveBeenLastCalledWith(
    "space",
    "agent",
    "t2",
    undefined,
    50,
    undefined,
    signal,
  );
});
it("requires private owned channel, approval, unique receipts and unambiguous threads", () => {
  expect(workflowOutput(run, "space", "owner", { ...channel, audience: "space" })).toBeUndefined();
  expect(output({ ...run, created_by: "other" })).toBeUndefined();
  expect(output({ ...run, pending_approval: { step_id: "a", title: "approve" } })).toBeUndefined();
  for (const change of [
    { queue_nonce: undefined },
    { queue_nonce: nonce(2) },
    { thread_id: "t2" },
    { status: "waiting_approval" },
  ]) {
    expect(
      output({ ...run, steps: run.steps.map((s, i) => (i ? s : { ...s, ...change })) }),
    ).toBeUndefined();
  }
});
it.each([
  [0, { client_nonce: nonce(4) }],
  [0, { body: { v: 1, text: "edited" } }],
  [1, { reply_to: "later" }],
  [1, { runner_user_id: "other" }],
  [1, { thread_id: "t2" }],
  [1, { stopped_by: "me" }],
  [
    1,
    {
      body: {
        v: 2,
        done: false,
        message: { role: "assistant", state: "completed", content: "streaming" },
      },
    },
  ],
  [
    1,
    {
      body: { v: 2, done: true, message: { role: "assistant", state: "failed", content: "error" } },
    },
  ],
] as const)("rejects a partial or changed pair (%#)", async (index, change) => {
  state.messages.mockResolvedValueOnce({
    messages: first.map((r, i) => (i === index ? { ...r, ...change } : r)),
  });
  await expect(output()!.read(new AbortController().signal)).rejects.toThrow();
});
it("stops at a session change", async () => {
  state.messages.mockImplementationOnce(() => {
    state.current = false;
    return { messages: first };
  });
  await expect(output()!.read(new AbortController().signal)).rejects.toThrow();
  expect(state.messages).toHaveBeenCalledOnce();
});

// Exercise the server ordering and exclusive `before` cursor. Numbers skip
// unrelated global sequence slots, so a full page may need an empty probe.
function history(size: number, prefix = 0) {
  const comments = Array.from({ length: size - first.length }, (_, i) => ({
    thread_id: "t1",
    id: "comment" + i,
    kind: "comment",
    sender_user_id: "owner",
    body: { v: 1, text: "unrelated" },
  }));
  return [...comments.slice(0, prefix), ...first, ...comments.slice(prefix)]
    .map((row, i) => ({ ...row, seq: 100 + 10 * i }))
    .reverse();
}
function pages(rows: ReturnType<typeof history>) {
  state.list.mockResolvedValue(threads(rows[0]!.seq));
  state.messages.mockImplementation((_s, _c, id, before, limit) => ({
    messages:
      id === "t1"
        ? rows.filter((row) => before === undefined || row.seq < before).slice(0, limit)
        : pair(2),
  }));
}

it("joins a reply to a prompt on the previous page using the same reader and abort signal", async () => {
  const { threadAPI } = await import("@/features/agents/channel-threads/thread_api");
  const rows = history(53);
  state.list.mockResolvedValue(threads(rows[0]!.seq));
  state.messages.mockImplementation(threadAPI.messages);
  const path = "/spaces/space/conversations/agent/agent-threads/";
  request
    .mockResolvedValueOnce({ messages: rows.slice(0, 50) })
    .mockResolvedValueOnce({ messages: rows.slice(50) })
    .mockResolvedValueOnce({ messages: pair(2) });
  const signal = new AbortController().signal;
  await expect(output()!.read(signal)).resolves.toBe("<value1> value2!");
  expect(request.mock.calls.map(([url]) => url)).toEqual([
    path + "t1/messages?limit=50",
    path + "t1/messages?limit=50&before=130",
    path + "t2/messages?limit=50",
  ]);
  for (const [, init] of request.mock.calls) {
    expect(init).toMatchObject({ method: "GET", cache: "no-store" });
    expect(init.signal).toBe(signal);
  }
  expect(state.list).toHaveBeenCalledTimes(2);
});
it.each([
  { kind: "move" },
  { id: "p0" },
  { seq: 110 },
  { seq: 120 },
  { seq: 3000 },
  { seq: 0 },
  { seq: 1.5 },
  { seq: Number.MAX_SAFE_INTEGER + 1 },
  { thread_id: "other" },
  { kind: "person", client_nonce: nonce(1) },
])("refuses an invalid older page even with all replies on the newest one (%#)", async (change) => {
  const rows = history(52, 2);
  pages(rows);
  state.messages
    .mockImplementationOnce(() => ({ messages: rows.slice(0, 50) }))
    .mockImplementationOnce(() => ({ messages: [rows[50], { ...rows[51], ...change }] }));
  await expect(output()!.read(new AbortController().signal)).rejects.toThrow();
  expect(state.messages).toHaveBeenCalledTimes(2);
});
it("verifies the 200-message boundary without accepting truncated history", async () => {
  pages(history(200));
  const signal = new AbortController().signal;
  await expect(output()!.read(signal)).resolves.toBe("<value1> value2!");
  expect(state.messages).toHaveBeenNthCalledWith(
    5,
    "space",
    "agent",
    "t1",
    100,
    1,
    undefined,
    signal,
  );
  pages(history(201, 1));
  await expect(output()!.read(signal)).rejects.toThrow();
});
it.each([
  { last_seq: 800 },
  { maker_user_id: "different" },
  { conversation_id: "changed" },
  { members: ["owner", "other"] },
])("checks the thread identity and head after paging (%#)", async (change) => {
  const rows = history(53);
  pages(rows);
  const original = threads(rows[0]!.seq);
  const refreshed = threads(rows[0]!.seq);
  Object.assign(refreshed.threads[0]!, change);
  state.list.mockResolvedValueOnce(original).mockResolvedValueOnce(refreshed);
  await expect(output()!.read(new AbortController().signal)).rejects.toThrow();
});
it("stops before another branch if the session changes on an older page", async () => {
  const rows = history(53);
  pages(rows);
  state.messages
    .mockImplementationOnce(() => ({ messages: rows.slice(0, 50) }))
    .mockImplementationOnce(() => {
      state.current = false;
      return { messages: rows.slice(50) };
    });
  await expect(output()!.read(new AbortController().signal)).rejects.toThrow();
  expect(state.messages).toHaveBeenCalledTimes(2);
});

function project(fields: { branch: number; name?: string }[]): WorkflowRun {
  return {
    ...run,
    steps: run.steps.map((s, i) =>
      i === 2 ? { ...s, output_join: undefined, output_fields: fields } : s,
    ),
  };
}
it("projects each verified final reply once, keeping object keys and values inert", async () => {
  const shaped = project([
    { branch: 2, name: "tests" },
    { branch: 1, name: "review" },
  ]);
  const prompt = pair(2);
  const content = '"},"fake":"value\n<script>';
  prompt[1]!.body.message!.content = content;
  state.messages.mockImplementation((_s, _c, id) => ({ messages: id === "t1" ? first : prompt }));
  const json = await output(shaped)!.read(new AbortController().signal);
  expect(JSON.parse(json)).toEqual({ tests: content, review: "value1" });
});
it("preserves declared array order across rerenders", async () => {
  const shaped = project([{ branch: 2 }, { branch: 1 }]);
  const reader = output(shaped)!;
  expect(JSON.parse(await reader.read(new AbortController().signal))).toEqual(["value2", "value1"]);
  expect(output(project([{ branch: 1 }, { branch: 2 }]))!.key).not.toBe(reader.key);
});
it("refuses malformed or mixed output shapes before reading messages", () => {
  for (const fields of [
    [{ branch: 1 }, { branch: 1 }],
    [{ branch: 0 }, { branch: 2 }],
    [{ branch: 1, name: "x" }, { branch: 2 }],
    [
      { branch: 1, name: "x" },
      { branch: 2, name: "x" },
    ],
    [
      { branch: 1, name: "__proto__" },
      { branch: 2, name: "y" },
    ],
    [{ branch: 1, eval: "x" }, { branch: 2 }],
  ])
    expect(output(project(fields))).toBeUndefined();
  const mixed = project([{ branch: 1 }, { branch: 2 }]);
  mixed.steps.at(-1)!.output_join = ["", "", ""];
  expect(output(mixed)).toBeUndefined();
  expect(state.list).not.toHaveBeenCalled();
});

it("reports only complete timed turns on a pinned computer, after validating every branch", async () => {
  const timed = (n: number) =>
    pair(n).map((row) =>
      row.kind === "agent"
        ? {
            ...row,
            body: {
              ...row.body,
              message: {
                ...row.body.message,
                createdAt: new Date(10_000 + n * 2000).toISOString(),
                durationMs: 1500,
              },
            },
          }
        : row,
    );
  state.messages.mockImplementation((_s, _c, id) => ({
    messages: id === "t1" ? [...timed(0), ...timed(1)] : timed(2),
  }));
  const report = vi.fn();
  const signal = new AbortController().signal;
  await output()!.read(signal, report);
  expect(report).toHaveBeenCalledWith(
    [1, 1, 2].map((branch, i) => ({
      branch,
      name: "Step " + i,
      startMs: 10_000 + i * 2000,
      durationMs: 1500,
    })),
  );
  report.mockClear();
  expect(output({ ...run, target_device_id: undefined })).toBeUndefined();
  expect(report).not.toHaveBeenCalled();
  state.messages.mockResolvedValueOnce({ messages: first });
  await expect(output()!.read(signal, report)).resolves.toBe("<value1> value2!");
  expect(report).not.toHaveBeenCalled();
  state.messages
    .mockResolvedValueOnce({ messages: [...timed(0), ...timed(1)] })
    .mockResolvedValueOnce({ messages: [] });
  await expect(output()!.read(signal, report)).rejects.toThrow();
  expect(report).not.toHaveBeenCalled();
});

function waiting(single = false): WorkflowRun {
  const steps = run.steps.map((step, index) =>
    index === 1
      ? {
          ...step,
          status: "waiting_approval",
          queue_nonce: undefined,
        }
      : step,
  );
  return {
    ...run,
    status: "waiting_approval",
    steps: single
      ? steps.slice(0, 2).map((step) => ({ ...step, thread_id: undefined, branch: undefined }))
      : steps,
    thread_id: single ? "t1" : undefined,
    pending_approval: {
      step_id: "1",
      title: "Step 1",
      details: "same",
      thread_id: single ? undefined : "t1",
    },
  };
}

it.each([true, false])(
  "reads precisely the approved prefix while waiting, single = %s",
  async (single) => {
    const reader = output(waiting(single))!;
    expect(reader.prior).toEqual({ name: "Step 0", approval: "1", branch: single ? undefined : 1 });
    expect(state.messages).not.toHaveBeenCalled();
    const report = vi.fn();
    await expect(reader.read(new AbortController().signal, report)).resolves.toBe("value0");
    expect(report).not.toHaveBeenCalled();
    expect(state.list).toHaveBeenCalledTimes(2);
    expect(state.messages).toHaveBeenCalledOnce();
    expect(state.messages.mock.calls[0]![2]).toBe("t1");
  },
);
it("reads the final reply from a single owned private workflow thread", async () => {
  const single = waiting(true);
  const final = {
    ...single,
    status: "queued",
    pending_approval: undefined,
    steps: single.steps.map((s, i) => ({ ...s, status: "queued", queue_nonce: nonce(i) })),
  };
  const source = output(final)!;
  expect(source.prior).toBeUndefined();
  expect(source.key).not.toBe(output(single)?.key);
  await expect(source.read(new AbortController().signal)).resolves.toBe("value1");
  expect(output({ ...final, thread_id: "../../foreign" })).toBeUndefined();
  expect(output({ ...final, thread_id: undefined })).toBeUndefined();
});
it("never borrows another branch's reply at a first-step gate", () => {
  const data = waiting();
  const steps = run.steps.map((s, i) =>
    i === 2 ? { ...s, needs_review: true, status: "waiting_approval", queue_nonce: undefined } : s,
  );
  expect(
    output({
      ...data,
      steps,
      pending_approval: { step_id: "2", title: "Step 2", thread_id: "t2", details: "same" },
    }),
  ).toBeUndefined();
  expect(state.messages).not.toHaveBeenCalled();
});
it("refuses a mismatched gate, duplicate receipt, incorrect channel or changed prior", async () => {
  const data = waiting();
  const gate = data.pending_approval!;
  for (const patch of [
    { title: "Step 0" },
    { step_id: "0" },
    { thread_id: "t2" },
    { details: "changed" },
  ])
    expect(output({ ...data, pending_approval: { ...gate, ...patch } })).toBeUndefined();
  expect(
    output({
      ...data,
      steps: data.steps.map((step, i) => (i === 2 ? { ...step, queue_nonce: nonce(0) } : step)),
    }),
  ).toBeUndefined();
  expect(workflowOutput(data, "space", "owner", { ...channel, readable: false })).toBeUndefined();
  const signal = new AbortController().signal;
  state.list.mockResolvedValueOnce(threads(4)).mockResolvedValueOnce(threads(5));
  await expect(output(data)!.read(signal)).rejects.toThrow();
  state.messages.mockResolvedValueOnce({
    messages: first.map((r, i) => (i === 1 ? { ...r, edited_at: "now" } : r)),
  });
  await expect(output(data)!.read(signal)).rejects.toThrow();
});
