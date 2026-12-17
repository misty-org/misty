import { useRef } from "react";
import { cleanup, render, screen, fireEvent, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { MistyComposer } from "@/features/agents/conversations/composer/MistyComposer";
import { useMistyDraftAttachments as store } from "@/features/agents/conversations/composer/draft_attachments";
import { createSnapShotSession } from "./window_snapshot";
import { useWindowSnapshot } from "./WindowSnapshot";

const env = vi.hoisted(() => ({
  cue: vi.fn(),
  active: true,
  enabled: true,
  window: "main",
  account: "a",
  profile: "p",
  epoch: 1,
  space: "s",
  device: "mac",
  invoke: vi.fn(),
  verify: vi.fn(),
  upload: vi.fn(),
  remove: vi.fn(),
  send: vi.fn(),
}));
vi.mock("@/native/invoke", () => ({ invoke: env.invoke }));
vi.mock("@/api/client/session", () => ({
  readAPIAccountId: () => env.account,
  readAPISessionGeneration: () => env.epoch,
  isAPISessionTransitioning: () => false,
  apiSessionInvalidEvent: "invalid-session",
}));
vi.mock("@/features/app-windows", () => ({
  currentWindowId: () => env.window,
  currentProfile: () => ({ id: env.profile }),
  spaceWindow: () => ({ spaceId: env.space }),
  useWorkspaceViewShown: () => true,
  onSpaceWindowSwitch: () => () => {},
  useProfileWindowStore: { subscribe: () => () => {} },
}));
vi.mock("@/features/settings/snap_shot", () => ({
  playCaptureCue: env.cue,
  snapShotsEnabled: () => env.enabled,
  useSnapShotsEnabled: () => env.enabled,
  useSnapShotModifier: () => "shift",
}));
vi.mock("@/features/agents/conversations/ask/local_agent_draft", () => ({
  verifyLocalAgentTarget: env.verify,
}));
vi.mock("@/features/agents/conversations/composer/misty_image_attachments", () => ({
  uploadMistyImage: env.upload,
  deleteMistyImage: env.remove,
}));
vi.mock("./channel_hosting", () => ({
  useChannelDevicesStore: {
    getState: () => ({ localDeviceId: "mac", byChannel: {}, pickedByChannel: { ch: env.device } }),
  },
}));

const place = { spaceId: "s", channelId: "ch", threadId: "t", agentId: "bot", projectId: "" };
const session = () => createSnapShotSession("a", place, "claude", () => env.active);
const row = {
  id: 18,
  pid: 71,
  appName: "Viewer",
  title: "Test",
  isMinimized: false,
  verifiedTarget: true,
};
// A static 1 px PNG. The native host is always mocked.
const dataUrl =
  "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+/av4AAAAASUVORK5CYII=";
const preview = {
  windowId: 18,
  pid: 71,
  appName: "Viewer",
  title: "Test",
  verifiedTarget: true,
  width: 1,
  height: 1,
  dataUrl,
  extractedText: "",
};
const prepared = {
  id: "attachment-1",
  name: "Window snapshot.png",
  state: "ready",
  mimeType: "image/png",
  byteSize: 20,
  width: 1,
  height: 1,
  previewUrl: "blob:preview",
};
const listCommand = "misty_list_os_windows";
const captureCommand = "misty_capture_window_snapshot";
const owner = { account: "a", profile: "p", spaceId: "s" };
const originalScroll = Object.getOwnPropertyDescriptor(HTMLElement.prototype, "scrollIntoView");
beforeEach(() => {
  vi.resetAllMocks();
  HTMLElement.prototype.scrollIntoView = vi.fn();
  Object.assign(env, {
    active: true,
    enabled: true,
    window: "main",
    account: "a",
    profile: "p",
    epoch: 1,
    space: "s",
    device: "mac",
  });
  store.setState({ accountId: "a", generation: 1, drafts: {}, replies: {}, stashes: {} });
  env.verify.mockResolvedValue({
    ctx: { account: "a" },
    channel: { project_id: null },
    agent: { engine: "claude" },
  });
  env.upload.mockResolvedValue(prepared);
  env.remove.mockResolvedValue(undefined);
  env.invoke.mockImplementation(async (cmd: string) => {
    if (cmd === listCommand) return [row];
    if (cmd === captureCommand) return preview;
    throw Error("Unexpected IPC");
  });
});
afterEach(() => {
  cleanup();
  if (originalScroll)
    Object.defineProperty(HTMLElement.prototype, "scrollIntoView", originalScroll);
  else Reflect.deleteProperty(HTMLElement.prototype, "scrollIntoView");
  expect(env.send).not.toHaveBeenCalled();
});

function Host({ shared = false }: { shared?: boolean }) {
  const textareaRef = useRef<HTMLTextAreaElement>(null);
  const snapshot = useWindowSnapshot({
    textareaRef,
    accountId: "a",
    agentName: "Test bot",
    engine: "claude",
    place: shared ? undefined : place,
    full: false,
  });
  return (
    <>
      <MistyComposer
        textareaRef={textareaRef}
        value="Existing prompt"
        onChange={vi.fn()}
        onSubmit={env.send}
        onAddFiles={vi.fn()}
        addMenuItems={snapshot.item}
      />
      {snapshot.dialog}
    </>
  );
}
async function showMenu() {
  fireEvent.pointerDown(screen.getByRole("button", { name: "Add" }), {
    button: 0,
    pointerType: "mouse",
  });
  await screen.findByRole("menuitem", { name: "Attach files" });
}
const item = "Choose a window to capture";

it("lists only on request, previews the exact selection, then attaches privately without sending", async () => {
  render(<Host />);
  await showMenu();
  expect(env.invoke).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("menuitem", { name: item }));
  const select = await screen.findByLabelText("Window");
  await waitFor(() => expect(select.hasAttribute("disabled")).toBe(false));
  expect(env.invoke).toHaveBeenCalledExactlyOnceWith(listCommand, { owner });
  const capture = screen.getByRole("button", { name: "Capture preview" });
  expect(capture.hasAttribute("disabled")).toBe(true);
  fireEvent.keyDown(select, { key: "Enter" });
  fireEvent.click(await screen.findByRole("option", { name: "Viewer — Test (#18)" }));
  expect(env.invoke).toHaveBeenCalledTimes(1);
  expect(env.cue).not.toHaveBeenCalled();
  fireEvent.click(capture);
  expect((await screen.findByAltText("Selected window preview")).getAttribute("src")).toBe(dataUrl);
  expect(env.cue).toHaveBeenCalledTimes(1);
  expect(env.invoke).toHaveBeenLastCalledWith(captureCommand, {
    owner,
    request: {
      windowId: 18,
      pid: 71,
      includeText: false,
      expected: { appName: "Viewer", title: "Test" },
    },
  });
  expect(env.upload).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Attach to draft" }));
  await waitFor(() => expect(store.getState().drafts).toEqual({ t: [prepared] }));
  expect(env.upload).toHaveBeenCalledExactlyOnceWith(
    expect.objectContaining({ name: "Window snapshot.png", type: "image/png" }),
    { conversationId: "t", canSave: expect.any(Function) },
  );
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(env.invoke).toHaveBeenCalledTimes(2);
});
it.each([true, false])("omits the action when shared or disabled (shared=%s)", async (shared) => {
  env.enabled = shared;
  render(<Host shared={shared} />);
  await showMenu();
  expect(screen.queryByRole("menuitem", { name: item })).toBeNull();
  expect(env.invoke).not.toHaveBeenCalled();
});
it("closes a pending list on leaving the private thread", async () => {
  const host = render(<Host />);
  env.invoke.mockReturnValueOnce(new Promise(() => {}));
  await showMenu();
  fireEvent.click(screen.getByRole("menuitem", { name: item }));
  await screen.findByRole("dialog");
  host.rerender(<Host shared />);
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(env.upload).not.toHaveBeenCalled();
});
it("allows cancellation from the preview without writing to the draft", async () => {
  render(<Host />);
  await showMenu();
  fireEvent.click(screen.getByRole("menuitem", { name: item }));
  const select = await screen.findByLabelText("Window");
  await waitFor(() => expect(select.hasAttribute("disabled")).toBe(false));
  fireEvent.keyDown(select, { key: "Enter" });
  fireEvent.click(await screen.findByRole("option", { name: "Viewer — Test (#18)" }));
  fireEvent.click(screen.getByRole("button", { name: "Capture preview" }));
  await screen.findByAltText("Selected window preview");
  fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(env.upload).not.toHaveBeenCalled();
  expect(store.getState().drafts).toEqual({});
});
it("blocks unsupported providers, lost ownership and expired sessions before listing", async () => {
  await expect(
    createSnapShotSession("a", place, "unsupported", () => true).list(),
  ).rejects.toThrow();
  await expect(createSnapShotSession("b", place, "claude", () => true).list()).rejects.toThrow();
  const picker = session();
  store.setState({ generation: 2 });
  await expect(picker.list()).rejects.toThrow();
  expect(env.invoke).not.toHaveBeenCalled();
  expect(env.verify).not.toHaveBeenCalled();
});
it("stops if the channel moves to another project during selection", async () => {
  const picker = session();
  await picker.list();
  env.verify.mockResolvedValueOnce({
    ctx: { account: "a" },
    channel: { project_id: "other" },
    agent: { engine: "claude" },
  });
  await expect(picker.capture("18")).rejects.toThrow();
  expect(env.cue).not.toHaveBeenCalled();
  expect(env.invoke).toHaveBeenCalledExactlyOnceWith(listCommand, { owner });
});
it("keeps unverified hosts, ambiguous and invalid windows out of capture", async () => {
  const picker = session();
  env.invoke.mockResolvedValueOnce([{ ...row, verifiedTarget: undefined }]);
  await expect(picker.list()).rejects.toThrow(/Update Misty/);
  env.invoke.mockResolvedValueOnce([row, { ...row, pid: 50 }]);
  await expect(picker.list()).rejects.toThrow();
  await expect(picker.capture("18")).rejects.toThrow();
  env.invoke.mockResolvedValueOnce([
    { ...row, title: "" },
    { ...row, isMinimized: true },
    { ...row, pid: 0 },
  ]);
  expect(await picker.list()).toEqual([]);
  await expect(picker.capture("18")).rejects.toThrow();
  expect(env.invoke).toHaveBeenCalledTimes(3);
});
it.each([
  { verifiedTarget: false },
  { windowId: 19 },
  { pid: 72 },
  { appName: "Other" },
  { title: "Changed" },
  { width: 2 },
  { extractedText: "private" },
  { dataUrl: "https://example.invalid" },
])("rejects mismatched capture results %o", async (overrides) => {
  const picker = session();
  await picker.list();
  env.invoke.mockResolvedValueOnce({ ...preview, ...overrides });
  await expect(picker.capture("18")).rejects.toThrow();
  await expect(picker.attach("18")).rejects.toThrow();
  expect(env.upload).not.toHaveBeenCalled();
});
it.each([
  { account: "b" },
  { profile: "p2" },
  { window: "other" },
  { space: "other" },
  { epoch: 3 },
  { device: "other" },
  { enabled: false },
  { active: false },
])("rejects a capture after a scope change %o", async (overrides) => {
  const picker = session();
  await picker.list();
  env.invoke.mockImplementationOnce(async () => {
    Object.assign(env, overrides);
    return preview;
  });
  await expect(picker.capture("18")).rejects.toThrow(/private chat or device changed/);
  await expect(picker.attach("18")).rejects.toThrow();
  expect(store.getState().drafts).toEqual({});
});
it("checks private membership before listing and on attachment, without forwarding data", async () => {
  const picker = session();
  env.verify.mockRejectedValueOnce(Error("Not private"));
  await expect(picker.list()).rejects.toThrow();
  expect(env.invoke).not.toHaveBeenCalled();
  await picker.list();
  await picker.capture("18");
  env.verify.mockRejectedValueOnce(Error("Changed permissions"));
  await expect(picker.attach("18")).rejects.toThrow();
  expect(env.upload).not.toHaveBeenCalled();
  for (const args of env.verify.mock.calls) expect(args).toEqual([place]);
});
it("forgets discarded previews and cleans up on stale draft writes", async () => {
  const picker = session();
  await picker.list();
  await picker.capture("18");
  picker.discard();
  await expect(picker.attach("18")).rejects.toThrow();
  await picker.capture("18");
  env.upload.mockImplementationOnce(async () => {
    env.device = "other";
    return prepared;
  });
  await expect(picker.attach("18")).rejects.toThrow();
  expect(env.remove).toHaveBeenCalledExactlyOnceWith(prepared);
  expect(store.getState().drafts).toEqual({});
});

function press(target: HTMLElement, code: string) {
  fireEvent.keyDown(target, { code, key: "Shift", shiftKey: true });
}

it("opens the focused private draft picker with both Shift keys and never captures automatically", async () => {
  render(<Host />);
  const field = screen.getByDisplayValue("Existing prompt");
  field.focus();
  press(field, "ShiftLeft");
  press(field, "ShiftLeft");
  expect(env.invoke).not.toHaveBeenCalled();
  press(field, "ShiftRight");
  await screen.findByLabelText("Window");
  expect(env.invoke.mock.calls.map(([name]) => name)).toEqual([listCommand]);
  expect(env.upload).not.toHaveBeenCalled();
});
it("doesn’t combine modifier keys across focus changes, IME, releases, or private scope loss", () => {
  const view = render(<Host />);
  const field = screen.getByDisplayValue("Existing prompt");
  field.focus();
  press(field, "ShiftLeft");
  fireEvent.keyUp(field, { code: "ShiftLeft" });
  press(field, "ShiftRight");
  field.blur();
  field.focus();
  press(field, "ShiftLeft");
  fireEvent.keyDown(field, { code: "ShiftRight", isComposing: true, shiftKey: true });
  view.rerender(<Host shared />);
  press(field, "ShiftLeft");
  press(field, "ShiftRight");
  expect(env.invoke).not.toHaveBeenCalled();
  expect(screen.queryByRole("dialog")).toBeNull();
});
