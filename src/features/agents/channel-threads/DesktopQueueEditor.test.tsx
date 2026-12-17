import { useRef } from "react";
import { dispatchShortcutEvent } from "@/features/shortcuts";
import {
  useComposerControlsShortcuts,
  type LatestQueueEdit,
} from "@/features/agents/conversations/composer/use_composer_controls_shortcuts";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import { deferred } from "@/tests/deferred";
import { threadAPI } from "./thread_api";
import { ThreadQueueRows } from "./ThreadQueueRows";
import type { OpenedQueueEntry } from "./thread_types";

const local = vi.hoisted(() => ({
  account: "me",
  generation: 4,
  headers: vi.fn(),
  request: vi.fn(),
  refresh: vi.fn(),
  legacy: vi.fn(),
  claim: vi.fn(),
  queue: [] as OpenedQueueEntry[],
  place: {
    spaceId: "some space",
    channelId: "ch/a",
    threadId: "t/a",
    projectId: "p",
    agentId: "agent",
  },
}));
vi.mock("@/api/client/session", () => ({
  isAPISessionTransitioning: () => false,
  readAPISessionGeneration: () => local.generation,
  readAPIAccountId: () => local.account,
  isAPISignedOut: () => false,
}));
vi.mock("@/api/client/device_headers", () => ({ readDeviceHeaders: local.headers }));
vi.mock("@/features/agents/spaces-gateway/spaces_gateway", () => ({
  spacesGateway: { get: () => ({ spaceRequest: local.request }) },
}));
vi.mock("@/features/account", () => ({
  useAccountAvatarUrl: () => "",
  useRemoteDevicesStore: (select: (state: unknown) => unknown) => select({ devices: [] }),
}));
vi.mock("./thread_runner", () => ({
  editQueued: local.legacy,
  claimQueued: local.claim,
  withdrawQueued: vi.fn(),
  myId: () => local.account,
}));
vi.mock("./thread_store", () => {
  const getState = () => ({
    threads: { [local.place.threadId]: { place: local.place, queue: local.queue } },
  });
  return {
    useThreadStore: Object.assign((select: (s: unknown) => unknown) => select(getState()), {
      getState,
    }),
    refreshQueue: local.refresh,
  };
});
const original: OpenedQueueEntry = {
  row: {
    id: "row/a",
    thread_id: local.place.threadId,
    sender_user_id: "me",
    client_nonce: "n",
    position: 1,
    edited_at: null,
    created_at: "",
    body: { text: "before", coreTask: { taskId: "task" } },
    revision: "opaque fingerprint",
  },
  text: "before",
};
const people = { me: "me", nameOf: () => "Me", versionOf: () => undefined };
const view = () => (
  <TooltipProvider>
    <ThreadQueueRows place={local.place} running={false} people={people} canSend />
  </TooltipProvider>
);
const path = "/spaces/some%20space/conversations/ch%2Fa/agent-threads/t%2Fa/queue/row%2Fa";
const holdPath = path + "/edit-hold";
const button = (name: string) => screen.getByRole("button", { name }) as HTMLButtonElement;
const click = (name: string) => fireEvent.click(button(name));
const enabled = () => waitFor(() => expect(button("Save").disabled).toBe(false));
function start() {
  const result = render(view());
  click("Edit queued message");
  const input = screen.getByRole("textbox") as HTMLTextAreaElement;
  fireEvent.change(input, { target: { value: "My draft" } });
  return { input, ...result };
}
const payload = (i: number) => JSON.parse(local.request.mock.calls[i][1].body);
beforeEach(() => {
  vi.resetAllMocks();
  local.account = "me";
  local.generation = 3;
  local.queue = [original];
  local.headers.mockResolvedValue({});
  local.request.mockResolvedValue({ status: "held" });
});
afterEach(() => {
  cleanup();
  expect(local.claim).not.toHaveBeenCalled();
});

it("acquires before PATCH and binds one explicit save to this row, revision and UUID", async () => {
  const pending = deferred<{ status: string }>();
  local.request.mockReturnValueOnce(pending.promise);
  const { input } = start();
  expect(button("Save").disabled).toBe(true);
  fireEvent.keyDown(input, { key: "Enter", metaKey: true });
  await waitFor(() =>
    expect(local.request).toHaveBeenCalledExactlyOnceWith(
      holdPath,
      expect.objectContaining({ method: "POST", cache: "no-store" }),
    ),
  );
  const id = payload(0).edit_id;
  expect(id).toMatch(/^[a-f0-9-]{36}$/);
  const stamp = { edit_id: id, expected_revision: original.row.revision };
  expect(payload(0)).toEqual({ ...stamp, action: "acquire" });
  await act(async () => pending.resolve({ status: "held" }));
  await enabled();
  click("Save");
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(local.request.mock.calls[1][0]).toBe(path);
  expect(local.request.mock.calls[1][1].method).toBe("PATCH");
  expect(payload(1)).toEqual({
    ...stamp,
    body: { v: 1, text: "My draft", coreTask: { taskId: "task" } },
  });
  expect(local.refresh).toHaveBeenCalledExactlyOnceWith(local.place);
  expect(local.legacy).not.toHaveBeenCalled();
  await waitFor(() => expect(payload(2)).toEqual({ ...stamp, action: "release" }));
});

it("offers retry without losing the draft when another editor is busy", async () => {
  local.request.mockResolvedValueOnce({ status: "busy" });
  const { input } = start();
  await screen.findByText(/another device/);
  expect(button("Save").disabled).toBe(true);
  click("Retry edit");
  await enabled();
  expect(input.value).toBe("My draft");
  expect(payload(0)).toEqual(payload(1));
  click("Cancel");
  await waitFor(() => expect(payload(2).action).toBe("release"));
});

it("retains local text across failed acquisition, lost write response and a remotely changed revision", async () => {
  local.request.mockRejectedValueOnce(Error("network"));
  const { input } = start();
  await screen.findByText(/couldn’t be verified/);
  click("Retry edit");
  await enabled();
  local.request.mockRejectedValueOnce(Error("secret"));
  click("Save");
  await screen.findByText(/confirm the edit/);
  expect(input.value).toBe("My draft");
  expect(screen.queryByText(/secret/)).toBeNull();
  local.request.mockResolvedValueOnce({ status: "changed" });
  click("Retry edit");
  await screen.findByText(/queued message changed/);
  expect(input.value).toBe("My draft");
  expect(button("Save").disabled).toBe(true);
  fireEvent.keyDown(input, { key: "Enter", ctrlKey: true });
  expect(local.request.mock.calls.filter(([, opt]) => opt.method === "PATCH")).toHaveLength(1);
});

it("blocks concurrent edits to the same text with a newer revision and releases the old identity", async () => {
  const { input, rerender } = start();
  await enabled();
  local.queue = [{ ...original, row: { ...original.row, revision: "new" } }];
  rerender(view());
  expect(button("Save").disabled).toBe(true);
  expect(input.value).toBe("My draft");
  expect(screen.getByText(/changed elsewhere/)).toBeTruthy();
  await waitFor(() => expect(payload(1)).toEqual({ ...payload(0), action: "release" }));
  expect(local.request).toHaveBeenCalledTimes(2);
});

it("never writes or releases under a replacement API session", async () => {
  const { input } = start();
  await enabled();
  local.generation++;
  click("Save");
  await screen.findByText(/confirm the edit/);
  expect(input.value).toBe("My draft");
  click("Cancel");
  expect(local.request).toHaveBeenCalledTimes(1);
});

it("uses the original edit callback only for a legacy row without a revision", async () => {
  const legacy = { ...original, row: { ...original.row, revision: undefined } };
  local.queue = [legacy];
  start();
  click("Save");
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(local.legacy).toHaveBeenCalledExactlyOnceWith(
    local.place,
    legacy,
    "My draft",
    expect.any(Function),
  );
  expect(local.request).not.toHaveBeenCalled();
});

it("aborts a stalled edit PATCH without replaying it", async () => {
  vi.useFakeTimers();
  try {
    local.request.mockImplementationOnce(
      (_path, { signal }: { signal: AbortSignal }) =>
        new Promise((_done, reject) =>
          signal.addEventListener("abort", () => reject(Error("timeout"))),
        ),
    );
    const result = threadAPI.editQueued("space", "channel", "thread", "entry", {
      body: { v: 1, text: "draft" },
      expected_revision: "rev",
      edit_id: crypto.randomUUID(),
    });
    const timed = expect(result).rejects.toThrow("timeout");
    await vi.advanceTimersByTimeAsync(20_000);
    await timed;
    expect(local.request).toHaveBeenCalledTimes(1);
  } finally {
    vi.useRealTimers();
  }
});

it.each(["owner", "session", "nonce", "edit time", "body", "revision"])(
  "blocks a stale legacy edit when the %s changes before Save",
  async (change) => {
    const legacy = { ...original, row: { ...original.row, revision: undefined } };
    local.queue = [legacy];
    const { input } = start();
    if (change === "owner") local.account = "replacement";
    if (change === "session") local.generation++;
    if (change === "nonce")
      local.queue = [{ ...legacy, row: { ...legacy.row, client_nonce: "new" } }];
    if (change === "edit time")
      local.queue = [{ ...legacy, row: { ...legacy.row, edited_at: "later" } }];
    if (change === "body")
      local.queue = [{ ...legacy, row: { ...legacy.row, body: { text: "before" } } }];
    if (change === "revision") local.queue = [original];
    click("Save");
    await screen.findByText(/queue changed/);
    expect(input.value).toBe("My draft");
    expect(local.legacy).not.toHaveBeenCalled();
    expect(local.request).not.toHaveBeenCalled();
  },
);

it.each(["legacy", "held"])(
  "rechecks an edited row after loading device headers for a %s save",
  async (mode) => {
    const headers = deferred<Record<string, string>>();
    local.headers.mockReturnValueOnce(headers.promise);
    const current = vi.fn(() => true);
    const writing = threadAPI.editQueued(
      "s",
      "c",
      "t",
      "entry",
      {
        body: { text: "draft" },
        ...(mode === "held" ? { edit_id: "edit", expected_revision: "rev" } : {}),
      },
      current,
    );
    current.mockReturnValue(false);
    headers.resolve({});
    await expect(writing).rejects.toThrow(/queue changed/);
    expect(local.request).not.toHaveBeenCalled();
  },
);

it("does not send legacy mobile text after a session switch during device lookup", async () => {
  const headers = deferred<Record<string, string>>();
  local.headers.mockReturnValueOnce(headers.promise);
  const writing = threadAPI.editQueued("s", "c", "t", "entry", { body: { text: "draft" } });
  local.generation++;
  headers.resolve({});
  await expect(writing).rejects.toThrow(/Session changed/);
  expect(local.request).not.toHaveBeenCalled();
});

it("preserves the unstamped mobile edit payload on a stable session", async () => {
  const body = { v: 1, text: "draft", coreTask: { taskId: "t" } };
  await threadAPI.editQueued("s", "c", "t", "entry", { body });
  expect(local.request).toHaveBeenCalledExactlyOnceWith(
    "/spaces/s/conversations/c/agent-threads/t/queue/entry",
    expect.objectContaining({ method: "PATCH", signal: expect.any(AbortSignal) }),
  );
  expect(payload(0)).toEqual({ body });
});

function EditableQueue({ canSend = true }: { canSend?: boolean }) {
  const editor = useRef<LatestQueueEdit>(null);
  const field = useRef<HTMLTextAreaElement>(null);
  useComposerControlsShortcuts(field, "me", true, editor);
  return (
    <TooltipProvider>
      <textarea
        aria-label="Current prompt"
        ref={field}
        defaultValue="still typing"
        onKeyDown={(e) => dispatchShortcutEvent(e.nativeEvent)}
      />
      <ThreadQueueRows
        editLatest={editor}
        place={local.place}
        running
        people={people}
        canSend={canSend}
      />
    </TooltipProvider>
  );
}
const editTail = (field: HTMLTextAreaElement, extra: KeyboardEventInit = {}) =>
  fireEvent.keyDown(field, { key: "ArrowUp", code: "ArrowUp", altKey: true, ...extra });
const tail = {
  ...original,
  text: "Tail",
  row: { ...original.row, id: "tail", revision: "last revision", position: 4 },
};
it("Alt+Up opens the collapsed tail through its exact edit hold and restores the untouched draft", async () => {
  local.queue = [
    original,
    ...["b", "c"].map((id) => ({ ...original, row: { ...original.row, id } })),
    tail,
  ];
  render(<EditableQueue />);
  const field = screen.getByLabelText("Current prompt") as HTMLTextAreaElement;
  field.focus();
  expect(screen.queryByText("Tail")).toBeNull();
  field.setSelectionRange(0, 4);
  expect(editTail(field)).toBe(true);
  field.setSelectionRange(1, 1);
  expect(editTail(field)).toBe(true);
  field.setSelectionRange(0, 0);
  for (const extra of [{ isComposing: true }, { repeat: true }, { keyCode: 229 }])
    expect(editTail(field, extra)).toBe(true);
  expect(local.request).not.toHaveBeenCalled();
  expect(editTail(field)).toBe(false);
  await enabled();
  expect(screen.getByDisplayValue("Tail")).toBeTruthy();
  expect(local.request).toHaveBeenCalledExactlyOnceWith(
    holdPath.replace("row%2Fa", "tail"),
    expect.objectContaining({ method: "POST" }),
  );
  expect(payload(0)).toMatchObject({ action: "acquire", expected_revision: "last revision" });
  click("Cancel");
  await waitFor(() => expect(payload(1).action).toBe("release"));
  await waitFor(() => expect(document.activeElement).toBe(field));
  expect(field.value).toBe("still typing");
  expect(screen.getAllByRole("listitem")).toHaveLength(4);
  expect(local.legacy).not.toHaveBeenCalled();
});
it("never edits an older item when the queue tail is foreign, failed, stale, moved or unavailable", () => {
  local.queue = [original, tail];
  const { rerender } = render(<EditableQueue canSend={false} />);
  const field = screen.getByLabelText("Current prompt") as HTMLTextAreaElement;
  field.focus();
  field.setSelectionRange(0, 0);
  expect(editTail(field)).toBe(true);
  for (const last of [
    { ...tail, row: { ...tail.row, sender_user_id: "other" } },
    { ...tail, failed: true },
    { ...tail, row: { ...tail.row, thread_id: "different" } },
  ]) {
    local.queue = [original, last];
    rerender(<EditableQueue />);
    expect(editTail(field)).toBe(true);
  }
  local.queue = [original];
  rerender(<EditableQueue />);
  local.queue = [original, tail];
  expect(editTail(field)).toBe(true);
  rerender(<EditableQueue />);
  local.generation++;
  expect(editTail(field)).toBe(true);
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(local.request).not.toHaveBeenCalled();
});
