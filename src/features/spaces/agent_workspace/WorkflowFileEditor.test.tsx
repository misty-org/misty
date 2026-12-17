import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { WorkbenchAutomationsPage } from "./WorkbenchAutomationsPage";
import { workflowSource } from "./workflow_module";
import type { SavedModule } from "./workflow_files";
const local = vi.hoisted(() => ({
  shown: true,
  offline: false,
  channel: "private",
  account: "me",
  profile: "p",
  space: "space",
  generation: 1,
  sync: vi.fn(),
  open: vi.fn(),
  invoke: vi.fn(),
  request: vi.fn(),
  dirty: vi.fn(),
  host: { id: "mac", name: "Studio", remote_control: true, online: true },
}));
vi.mock("@/features/account", () => ({
  useAuth: () => ({ user: { id: "me" } }),
  useHostsStore: Object.assign(
    (read: (s: unknown) => unknown) => read({ devices: [local.host], loaded: true }),
    { getState: () => ({ load: async () => {} }) },
  ),
  activeHostOf: () => local.host,
  computerDevicesOf: () => [local.host],
}));
vi.mock("@/features/spaces/list/use_spaces_store", () => ({ useSpacesStore: () => true }));
vi.mock("@/features/agents", () => ({
  agentThreadPath: (_: string, channel: string, thread: string) => "/" + channel + "/" + thread,
}));
vi.mock("@/shared/lib/open_route", () => ({ requestOpenRoute: local.open }));
vi.mock("@/features/agents/project_repository", async () => {
  const { Button, Textarea } = await import("@misty/ui");
  return {
    WorkspaceSourcePreview: ({
      binding,
    }: {
      binding: {
        text: string;
        saving: boolean;
        privateBuffer?: boolean;
        onChange: (value: string) => void;
        onSave: () => void;
      };
    }) => {
      expect(binding.privateBuffer).toBe(true);
      return (
        <>
          <Textarea
            aria-label="Source"
            value={binding.text}
            onChange={(e) => binding.onChange(e.target.value)}
          />
          <Button disabled={binding.saving} onClick={binding.onSave}>
            Save
          </Button>
        </>
      );
    },
  };
});
vi.mock("@/features/app-windows", () => ({
  currentProfile: () => ({ id: local.profile }),
  spaceWindow: () => ({ spaceId: local.space }),
  setBrowserWebviewsSuspended: local.sync,
  useWorkspaceViewId: () => "view",
  useWorkspaceViewShown: () => local.shown,
  setWorkspaceFileDirty: local.dirty,
}));
vi.mock("@/api/client/session", () => ({
  readAPIAccountId: () => local.account,
  readAPISessionGeneration: () => local.generation,
  isAPISessionTransitioning: () => false,
}));
vi.mock("@/native/invoke", () => ({ invoke: local.invoke }));
vi.mock("@/features/spaces/api/api", () => ({ spaceRequest: local.request }));
vi.mock("@/features/spaces/chat/space_conversations_resource", () => ({
  useSpaceConversationList: () =>
    local.offline
      ? { error: new Error("offline") }
      : {
          data: [
            {
              id: local.channel,
              space_id: local.space,
              readable: true,
              title: "Local",
              audience: "single",
              agent_id: "agent",
              kind: "agent",
              permissions: ["messages.write"],
            },
          ],
        },
}));
const sample = workflowSource({
  workflow_id: "audit",
  workflow_name: "Manual review",
  steps: [{ name: "Review", message: "Look at the tests", needs_review: true }],
});
const storage = new Map<string, SavedModule>();
const requests = () => local.request.mock.calls.filter(([, init]) => init.method === "POST");
beforeEach(() => {
  Element.prototype.scrollIntoView ??= () => {};
  vi.resetAllMocks();
  storage.clear();
  Object.assign(local, {
    shown: true,
    offline: false,
    generation: 1,
    account: "me",
    profile: "p",
    space: "space",
  });
  local.request.mockImplementation(async (path: string, init: RequestInit) => {
    if (init.method === "POST")
      return {
        id: "run",
        space_id: "space",
        channel_id: "private",
        created_by: "me",
        workflow_name: "Test",
        started_at: new Date().toISOString(),
        status: "queued",
        steps: [],
      };
    return path.endsWith("schedules") ? { schedules: [] } : { runs: [] };
  });
  local.invoke.mockImplementation(async (cmd, { scope, request: r }) => {
    expect(cmd).toBe("agent_workflow_files");
    expect(scope).toEqual({ account: "me", profile: "p", spaceId: "space" });
    if (r.kind === "list") return [...storage.keys()];
    if (r.kind === "read") return storage.get(r.name) ?? null;
    const original = storage.get(r.name)?.revision ?? null;
    if (original !== r.expected) throw "File changed";
    if (r.kind === "delete") {
      storage.delete(r.name);
      return null;
    }
    if (r.kind === "save") {
      const entry = { revision: crypto.randomUUID(), source: r.source };
      storage.set(r.name, entry);
      return entry;
    }
    throw new Error("Unexpected operation");
  });
});
afterEach(cleanup);
async function click(name: string) {
  fireEvent.click(await screen.findByRole("button", { name }));
}
async function open() {
  render(<WorkbenchAutomationsPage spaceId="space" />);
  await screen.findByText("No schedules yet.");
  fireEvent.click(screen.getByText("Workflows"));
  await click("Definitions");
  await screen.findByRole("dialog", { name: "Workflow definitions" });
}
async function create() {
  await open();
  await click("New file");
  const editor = await screen.findByLabelText("Source");
  fireEvent.change(editor, { target: { value: sample } });
  fireEvent.change(screen.getByLabelText("File name"), { target: { value: "example" } });
  fireEvent.keyDown(editor, {
    key: "s",
    ctrlKey: !navigator.platform.includes("Mac"),
    metaKey: navigator.platform.includes("Mac"),
  });
  await screen.findByText("Saved on this computer.");
  return editor;
}
it("saves the exact TypeScript and queues only the reviewed steps after explicit Start", async () => {
  await create();
  expect(storage.get("example.ts")?.source).toBe(sample);
  expect(requests()).toHaveLength(0);
  await click("Review steps");
  expect(await screen.findByText("Look at the tests")).toBeTruthy();
  expect(requests()).toHaveLength(0);
  await click("Start workflow");
  await waitFor(() => expect(requests()).toHaveLength(1));
  const [path, init] = requests()[0]!;
  expect(path).toBe("/spaces/space/workflows/runs");
  expect(JSON.parse(init.body)).toEqual({
    channel_id: "private",
    target_device_id: "mac",
    workflow_id: "audit",
    workflow_name: "Manual review",
    steps: [{ name: "Review", message: "Look at the tests", needs_review: true }],
  });
  expect(local.dirty).toHaveBeenCalledWith(expect.any(String), "view", true);
  expect(local.sync).toHaveBeenLastCalledWith(false, expect.any(String));
});
it("keeps local edits after an external change and asks before replacing or deleting", async () => {
  const editor = await create();
  const edited = sample.replace("Look at the tests", "Review docs");
  fireEvent.change(editor, { target: { value: edited } });
  storage.set("example.ts", {
    revision: "other",
    source: sample.replace("Look at the tests", "External"),
  });
  await click("Refresh definitions");
  await click("Replace on disk");
  expect(storage.get("example.ts")?.revision).toBe("other");
  await click("Replace");
  await waitFor(() => expect(storage.get("example.ts")?.source).toBe(edited));
  await click("Delete workflow file");
  expect(storage.size).toBe(1);
  await click("Delete");
  await waitFor(() => expect(storage.size).toBe(0));
  expect(requests()).toHaveLength(0);
});
it("blocks stale versions at dispatch", async () => {
  await create();
  await click("Review steps");
  storage.set("example.ts", { revision: "different", source: sample });
  await click("Start workflow");
  await screen.findByText(/This workflow changed/);
  expect(requests()).toHaveLength(0);
});
it.each(["space", "profile", "account", "generation"] as const)(
  "checks %s ownership again when transferring the reviewed draft",
  async (key) => {
    await create();
    await click("Review steps");
    if (key === "generation") local.generation++;
    else local[key] = "other";
    await click("Start workflow");
    await screen.findByText(/Reopen .* in the original Space\./);
    expect(requests()).toHaveLength(0);
  },
);
it("blocks syntax errors, preserves unsupported code as text and never offers to run it", async () => {
  await open();
  await click("New file");
  const editor = await screen.findByLabelText("Source");
  fireEvent.change(editor, { target: { value: "export default ;" } });
  expect(screen.getByRole("button", { name: "Save" })).toHaveProperty("disabled", true);
  fireEvent.change(editor, { target: { value: 'import { x } from "./helper";\n' + sample } });
  expect(screen.queryByRole("button", { name: "Review steps" })).toBeNull();
  await click("Save");
  await screen.findByText("Saved on this computer.");
  expect(screen.queryByRole("button", { name: "Review steps" })).toBeNull();
  expect(requests()).toHaveLength(0);
});

it("opens and saves local definitions when the channel service is unavailable", async () => {
  local.offline = true;
  storage.set("example.ts", { revision: "one", source: sample });
  render(<WorkbenchAutomationsPage spaceId="space" />);
  fireEvent.click(screen.getByText("Workflows"));
  await click("Definitions");
  const picker = await screen.findByRole("combobox", { name: "Definition file" });
  await waitFor(() => expect(picker).toHaveProperty("disabled", false));
  fireEvent.keyDown(picker, { key: "Enter" });
  fireEvent.click(await screen.findByRole("option", { name: "example.ts" }));
  const editor = await screen.findByLabelText("Source");
  expect(editor).toHaveProperty("value", sample);
  const edited = sample.replace("Look at the tests", "Review docs");
  fireEvent.change(editor, { target: { value: edited } });
  await click("Save");
  await screen.findByText("Saved on this computer.");
  expect(storage.get("example.ts")?.source).toBe(edited);
  await click("Review steps");
  expect(await screen.findByRole("button", { name: "Start workflow" })).toHaveProperty(
    "disabled",
    true,
  );
  expect(requests()).toHaveLength(0);
});
it("expands typed prompts only for this review and sends the displayed text without saving the inputs", async () => {
  await open();
  await click("New file");
  const source = sample
    .replace(
      "project: Schema.String",
      "project: Schema.String, topic: Schema.String, count: Schema.Number",
    )
    .replace('"Look at the tests"', "`Read ${payload.count} on ${payload.topic}`")
    .replace('title("Manual review")', "title(`Review ${payload.topic}`)");
  const editor = await screen.findByLabelText("Source");
  fireEvent.change(editor, { target: { value: source } });
  fireEvent.change(screen.getByLabelText("File name"), { target: { value: "input" } });
  await click("Save");
  await screen.findByText("Run inputs");
  expect(screen.getByRole("button", { name: "Review steps" })).toHaveProperty("disabled", true);
  fireEvent.change(screen.getByLabelText("topic"), { target: { value: "Session settings" } });
  fireEvent.change(screen.getByLabelText("count"), { target: { value: "3" } });
  await click("Review steps");
  expect(await screen.findByText("Review Session settings")).toBeTruthy();
  expect(screen.getByText("Read 3 on Session settings")).toBeTruthy();
  expect(requests()).toHaveLength(0);
  await click("Start workflow");
  await waitFor(() => expect(requests()).toHaveLength(1));
  const body = JSON.parse(requests()[0]![1].body);
  expect(body.steps).toEqual([
    { name: "Review", message: "Read 3 on Session settings", needs_review: true },
  ]);
  expect(body.workflow_name).toBe("Review Session settings");
  expect(storage.get("input.ts")?.source).toEqual(source);
});

it("reuses a start key after a lost response and rotates it on a successful run", async () => {
  await create();
  await click("Review steps");
  local.request.mockRejectedValueOnce(new Error("Response lost"));
  await click("Start workflow");
  await screen.findByText(/Response lost/);
  expect(requests()).toHaveLength(1);
  await click("Start workflow");
  await screen.findByText(/Prompts queued/);
  await click("Start workflow");
  await waitFor(() => expect(requests()).toHaveLength(3));
  const [first, retry, next] = requests().map(([, init]) => init.headers["Idempotency-Key"]);
  expect(first).toMatch(/^[a-f0-9-]{36}$/);
  expect(retry).toBe(first);
  expect(next).not.toBe(retry);
});

it("retains an edited definition across hidden tabs and defers navigation until it is closed", async () => {
  const onEditingChange = vi.fn();
  const panel = (mode: "workflows" | "schedules") => (
    <WorkbenchAutomationsPage spaceId="space" mode={mode} onEditingChange={onEditingChange} />
  );
  const view = render(panel("workflows"));
  await click("Definitions");
  await click("New file");
  fireEvent.change(await screen.findByLabelText("Source"), { target: { value: sample } });
  await waitFor(() => expect(onEditingChange).toHaveBeenLastCalledWith(true));
  local.shown = false;
  view.rerender(panel("schedules"));
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(local.sync).toHaveBeenLastCalledWith(false, expect.any(String));
  expect(local.dirty).toHaveBeenLastCalledWith(expect.any(String), "view", true);
  local.shown = true;
  view.rerender(panel("schedules"));
  expect(await screen.findByLabelText("Source")).toHaveProperty("value", sample);
  await click("Close");
  await click("Discard");
  await screen.findByText("No schedules yet.");
  expect(local.dirty).toHaveBeenLastCalledWith(expect.any(String), "view", false);
  expect(requests()).toHaveLength(0);
  expect(storage.size).toBe(0);
});

it("starts separate private threads from the custom form and reviews exactly one branch", async () => {
  render(<WorkbenchAutomationsPage mode="workflows" spaceId="space" />);
  const picker = await screen.findByRole("combobox", { name: "Choose workflow" });
  fireEvent.keyDown(picker, { key: "Enter" });
  fireEvent.click(await screen.findByRole("option", { name: "Custom workflow" }));
  const type = (name: string, value: string) =>
    fireEvent.change(screen.getByLabelText(name), { target: { value } });
  type("Workflow name", "Parallel checks");
  type("Step 1 name", "Check code");
  type("Step 1 message", "Read implementation");
  const limit = screen.getByRole("combobox", { name: "Time limit for step 1" });
  fireEvent.keyDown(limit, { key: "Enter" });
  fireEvent.click(await screen.findByRole("option", { name: "1 minute" }));
  await click("Add step");
  expect(screen.getByText(/Only the last step/)).toBeTruthy();
  expect(screen.getByRole("button", { name: "Start workflow" })).toHaveProperty("disabled", true);
  fireEvent.click(screen.getByText("New parallel branch"));
  type("Step 2 name", "Check docs");
  type("Step 2 message", "Read docs");
  expect(screen.getByText(/2 private threads/)).toBeTruthy();
  expect(requests()).toHaveLength(0);
  const steps = [
    {
      name: "Check code",
      message: "Read implementation",
      needs_review: false,
      branch: 1,
      timeout_ms: 60000,
    },
    { name: "Check docs", message: "Read docs", needs_review: true, branch: 2 },
  ];
  const run = {
    id: "run",
    space_id: "space",
    channel_id: "private",
    target_device_id: "mac",
    created_by: "me",
    workflow_name: "Parallel checks",
    workflow_id: "custom",
    started_at: new Date().toISOString(),
    status: "waiting_approval",
    steps: steps.map((step, i) => ({
      ...step,
      id: "s" + i,
      thread_id: "thread-" + i,
      status: i ? "waiting_approval" : "queued",
    })),
    pending_approval: {
      step_id: "s1",
      thread_id: "thread-1",
      title: "Check docs",
      details: "Read docs",
    },
  };
  local.request.mockResolvedValueOnce(run).mockResolvedValueOnce({
    ...run,
    pending_approval: undefined,
    status: "queued",
    steps: run.steps.map((s) => ({ ...s, status: "queued" })),
  });
  await click("Start workflow");
  await screen.findByText("Open thread 2");
  expect(screen.getByText("Stop after 1 minute")).toBeTruthy();
  expect(JSON.parse(requests()[0]![1].body)).toEqual({
    workflow_id: "custom",
    workflow_name: "Parallel checks",
    channel_id: "private",
    target_device_id: "mac",
    steps,
  });
  await click("Open thread 1");
  await click("Open thread 2");
  expect(local.open.mock.calls).toEqual([
    ["/private/thread-0", true],
    ["/private/thread-1", true],
  ]);
  expect(requests()).toHaveLength(1);
  await click("Approve step");
  await screen.findByText(/Open each thread for results/);
  expect(JSON.parse(requests()[1]![1].body)).toEqual({
    step_id: "s1",
    thread_id: "thread-1",
    approved: true,
  });
});
