import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import { SideChatAccess } from "@/features/agents/conversations/view/side_chat_drafts";
import { dispatchShortcutEvent } from "@/features/shortcuts";
import { detectShortcutPlatform } from "@/shared/shortcuts/bindings";
import { deferred } from "@/tests/deferred";
import { QueuedSteering } from "./QueuedSteering";
import type { OpenedQueueEntry } from "./thread_types";

const env = vi.hoisted(() => ({
  account: "me",
  generation: 1,
  picked: "",
  focused: true,
  single: true,
  place: {
    spaceId: "space",
    channelId: "channel",
    threadId: "thread",
    agentId: "agent",
    projectId: "project",
  },
  queue: [] as OpenedQueueEntry[],
  turn: { nonce: "first", connection_id: "desktop", message_id: "prompt" },
  request: vi.fn(),
  refresh: vi.fn(),
  steer: vi.fn(),
  remember: vi.fn(),
}));
vi.mock("@/api/client/session", () => ({
  isAPISessionTransitioning: () => false,
  readAPISessionGeneration: () => env.generation,
  readAPIAccountId: () => env.account,
  isAPISignedOut: () => false,
}));
vi.mock("@/api/client/device_headers", () => ({
  readDeviceHeaders: async () => ({ "X-Misty-Device": "here" }),
}));
vi.mock("@/features/agents/spaces-gateway/spaces_gateway", () => ({
  spacesGateway: { get: () => ({ spaceRequest: env.request }) },
}));
vi.mock("./thread_runner", () => ({
  myId: () => env.account,
  queuedSteeringTarget: () => env.turn,
  steerThreadTurn: env.steer,
}));
vi.mock("./thread_store", () => ({
  useThreadStore: {
    getState: () => ({ threads: { thread: { place: env.place, queue: env.queue } } }),
  },
  refreshQueue: env.refresh,
  rememberRow: env.remember,
}));
vi.mock("./channel_hosting", () => ({
  useChannelDevicesStore: {
    getState: () => ({
      localDeviceId: "here",
      pickedByChannel: { channel: env.picked },
      byChannel: {},
    }),
  },
}));
vi.mock("@/features/agents/context-panel/panes/panel_thread", () => ({
  panelIdentity: () => String(env.generation),
  panelThread: () => ({ lease_user_id: "me", run_sender_user_id: "me", run_message_id: "prompt" }),
}));
vi.mock("@/features/app-windows", () => ({ useWorkspaceViewFocused: () => env.focused }));
vi.mock("@/features/agents/conversations/view/side_chat_drafts", async () => ({
  SideChatAccess: (await import("react")).createContext(null),
}));
const revision = "a".repeat(64);
const note = {
  id: "saved",
  kind: "comment",
  client_nonce: "n",
  thread_id: "thread",
  sender_user_id: "me",
  body: { v: 1, text: "first" },
};
beforeEach(() => {
  vi.clearAllMocks();
  Object.assign(env, {
    account: "me",
    generation: 1,
    picked: "",
    focused: true,
    single: true,
    turn: { nonce: "first", connection_id: "desktop", message_id: "prompt" },
  });
  env.refresh.mockResolvedValue(undefined);
  env.remember.mockResolvedValue(undefined);
  env.steer.mockResolvedValue(true);
  env.request.mockImplementation(async (path: string) =>
    path.endsWith("/edit-hold") ? { status: "held" } : note,
  );
  env.queue = ["first", "second"].map((text, i) => ({
    text,
    failed: false,
    row: {
      id: "item" + i,
      thread_id: "thread",
      sender_user_id: "me",
      client_nonce: i ? "m" : "n",
      position: i + 1,
      edited_at: null,
      created_at: "",
      body: { v: 1, text },
      revision,
    },
  }));
});
afterEach(cleanup);
function View() {
  return (
    <TooltipProvider>
      <SideChatAccess.Provider
        value={{ account: "me", origin: env.place, single: env.single, writable: true }}
      >
        <div className="agents-chat">
          <textarea
            defaultValue="new draft"
            onKeyDown={(e) => dispatchShortcutEvent(e.nativeEvent)}
          />
          <QueuedSteering account="me" run="run" entry={env.queue[0]} place={env.place} />
        </div>
      </SideChatAccess.Provider>
    </TooltipProvider>
  );
}
const show = () => fireEvent.click(screen.getByText("Steer with first message"));
const accept = () => fireEvent.click(screen.getByText("Steer now"));
const payload = (i: number) => JSON.parse(env.request.mock.calls[i][1].body);
const path = "/spaces/space/conversations/channel/agent-threads/thread/queue/item0";
it("reviews the exact first message and never consumes the unsent draft", async () => {
  Object.assign(env.queue[0].row, { target_pinned: true, target_device_id: null });
  render(<View />);
  const field = screen.getByDisplayValue("new draft");
  field.focus();
  const mac = detectShortcutPlatform() === "macos";
  const press = (extra: KeyboardEventInit = {}) =>
    fireEvent.keyDown(field, {
      key: "Enter",
      code: "Enter",
      metaKey: mac,
      ctrlKey: !mac,
      altKey: true,
      shiftKey: true,
      ...extra,
    });
  for (const extra of [{ isComposing: true }, { repeat: true }, { keyCode: 229 }])
    expect(press(extra)).toBe(true);
  field.className = "xterm";
  expect(press()).toBe(true);
  field.className = "";
  field.setAttribute("data-misty-dictating", "");
  expect(press()).toBe(true);
  field.removeAttribute("data-misty-dictating");
  expect(press()).toBe(false);
  expect(screen.getByText("first")).toBeTruthy();
  expect(screen.queryByText("second")).toBeNull();
  expect(env.request).not.toHaveBeenCalled();
  expect(env.steer).not.toHaveBeenCalled();
  accept();
  await waitFor(() => expect(env.steer).toHaveBeenCalledExactlyOnceWith(env.place, "first"));
  expect(env.request.mock.calls.map(([url]) => url)).toEqual([
    path + "/edit-hold",
    path + "/steer",
  ]);
  const stamp = { edit_id: payload(0).edit_id, expected_revision: revision };
  expect(stamp.edit_id).toBeTruthy();
  expect(payload(0)).toEqual({ ...stamp, action: "acquire" });
  expect(payload(1)).toEqual({ ...stamp, connection_id: "desktop", message_id: "prompt" });
  expect(env.remember).toHaveBeenCalledExactlyOnceWith(env.place, note);
  expect(env.remember.mock.invocationCallOrder[0]).toBeLessThan(
    env.steer.mock.invocationCallOrder[0],
  );
  expect(screen.getByDisplayValue("new draft")).toBeTruthy();
  expect(env.queue).toHaveLength(2);
});
it.each([
  { sender_user_id: "user" },
  { target_device_id: "here" },
  { target_pinned: true },
  { host_only: true },
  { body: { ...note.body, coreTask: {} } },
  { body: { ...note.body, workflow_timeout_ms: 1200 } },
  { revision: undefined },
  { body: { v: 1, text: "/stop" } },
])("hides ineligible first messages %o", (fields) => {
  Object.assign(env.queue[0].row, fields);
  if (fields.body) env.queue[0].text = fields.body.text;
  render(<View />);
  expect(screen.queryByText("Steer with first message")).toBeNull();
});
it("requires a single private channel and a local device", () => {
  env.single = false;
  const view = render(<View />);
  expect(screen.queryByText("Steer with first message")).toBeNull();
  env.single = true;
  env.picked = "remote";
  view.rerender(<View />);
  show();
  expect(screen.getByRole("alert")).toBeTruthy();
  expect(screen.queryByText("Steer now")).toBeNull();
  expect(env.request).not.toHaveBeenCalled();
});
it.each(["generation", "account", "turn", "device", "reorder", "nonce", "body"])(
  "checks %s before taking the hold",
  async (field) => {
    render(<View />);
    show();
    if (field === "generation") env.generation++;
    if (field === "account") env.account = "other";
    if (field === "turn") env.turn = { ...env.turn, nonce: "later" };
    if (field === "device") env.picked = "remote";
    if (field === "reorder") env.queue.reverse();
    if (field === "nonce") env.queue[0].row.client_nonce = "later";
    if (field === "body") env.queue[0].row.body = { v: 1, text: "later" };
    accept();
    await act(async () => {});
    expect(env.request).not.toHaveBeenCalled();
    expect(env.steer).not.toHaveBeenCalled();
  },
);
it("releases the stamp when the queue order changes before the hold", async () => {
  const hold = deferred<{ status: string }>();
  env.request.mockReturnValueOnce(hold.promise);
  render(<View />);
  show();
  accept();
  await waitFor(() => expect(env.request).toHaveBeenCalledTimes(1));
  env.queue.reverse();
  await act(async () => hold.resolve({ status: "held" }));
  expect(env.request.mock.calls.map(([url]) => url)).toEqual([
    path + "/edit-hold",
    path + "/edit-hold",
  ]);
  expect(payload(1)).toEqual({ ...payload(0), action: "release" });
  expect(env.steer).not.toHaveBeenCalled();
});
it("never resumes a pending steer after the pane loses and regains focus", async () => {
  const transfer = deferred<typeof note>();
  env.request.mockResolvedValueOnce({ status: "held" }).mockReturnValueOnce(transfer.promise);
  const view = render(<View />);
  show();
  accept();
  await waitFor(() => expect(env.request).toHaveBeenCalledTimes(2));
  env.focused = false;
  view.rerender(<View />);
  env.focused = true;
  view.rerender(<View />);
  await act(async () => transfer.resolve(note));
  expect(env.steer).not.toHaveBeenCalled();
  expect(env.remember).not.toHaveBeenCalled();
});
it.each(["lost", "wrong", "refused"])(
  "keeps the private comment recoverable after a %s reply and never retries",
  async (reply) => {
    env.request.mockResolvedValueOnce({ status: "held" });
    if (reply === "lost") env.request.mockRejectedValueOnce(Error("private error"));
    if (reply === "wrong") env.request.mockResolvedValueOnce({ ...note, client_nonce: "other" });
    env.steer.mockResolvedValue(false);
    render(<View />);
    show();
    accept();
    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toMatch(/private comments/);
    expect(alert.textContent).not.toContain("private error");
    expect(env.steer).toHaveBeenCalledTimes(reply === "refused" ? 1 : 0);
    expect(screen.queryByText("Steer now")).toBeNull();
  },
);
