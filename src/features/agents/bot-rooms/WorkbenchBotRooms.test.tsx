import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { AiInvocationRequest } from "@/features/agents/runs/invocations/invocation_types";
import { WorkbenchBotRooms } from "./WorkbenchBotRooms";
import { botRooms } from "./room_records";

const fixture = vi.hoisted(() => ({
  owner: { account: "me", profile: "desktop", spaceId: "s", generation: 18 },
  bots: [
    { id: "a", engine: "claude", name: "Ada" },
    { id: "b", engine: "codex", name: "Kit" },
  ].map((b) => ({ ...b, enabled: true, owner_user_id: "me", space_id: "s", revision: "old" })),
  store: vi.fn(),
  prepare: vi.fn(),
  launch: vi.fn(),
  stop: vi.fn(),
  onOpen: vi.fn(),
  onBusyChange: vi.fn(),
  load: vi.fn(),
  replies: new Map<string, (phase: string, text: string) => void>(),
}));
vi.mock("@/features/app-windows", () => ({
  onSpaceWindowSwitch: () => () => {},
  useProfileWindowStore: { subscribe: () => () => {} },
  spaceWindow: () => ({ spaceId: fixture.owner.spaceId }),
  currentProfile: () => ({ id: fixture.owner.profile }),
}));
vi.mock("@/api/client/session", () => ({
  apiSessionInvalidEvent: "fixture:logout",
  readAPIAccountId: () => fixture.owner.account,
  readAPISessionGeneration: () => fixture.owner.generation,
  isAPISessionTransitioning: () => false,
}));
vi.mock("@/shared/lib/open_route", () => ({ requestOpenRoute: vi.fn() }));
vi.mock("@/features/agents/channel-threads/thread_body", () => ({}));
vi.mock("@/features/agents/personal/agent_account", () => ({
  agentAccountId: () => fixture.owner.account,
}));
vi.mock("@/features/agents/personal/personal_agents_store", () => {
  const getState = () => ({ accountId: "me", agents: fixture.bots, load: fixture.load });
  return {
    usePersonalAgentsStore: Object.assign(
      (selector: (s: ReturnType<typeof getState>) => unknown) => selector(getState()),
      { getState },
    ),
  };
});
vi.mock("@/features/agents/personal/AgentAvatar", () => ({ AgentAvatar: () => null }));
vi.mock("@/features/agents/engines/engines_api", () => ({
  listEngines: fixture.prepare,
  useEnginesList: () => ({ data: [] }),
}));
vi.mock("@/native/invoke", () => ({ invoke: fixture.store }));
vi.mock("@/features/agents/channel-threads/PrivateFileReview", () => ({
  usePrivateOutput: () => ({ content: "Live" }),
}));
vi.mock("@/features/agents/channel-threads/private_file_run", () => ({
  runPrivateTurn: (
    check: () => void,
    update: (state: unknown) => void,
    prepare: (cb: () => void) => Promise<AiInvocationRequest>,
  ) => {
    update({ phase: "preparing" });
    let target = "";
    void prepare(check).then((request) => {
      check();
      fixture.launch(request);
      target = request.agentId!;
      fixture.replies.set(target, (phase, text) => update({ phase, message: { content: text } }));
      update({ phase: "running" });
    });
    return async () => {
      fixture.stop(target);
      fixture.replies.get(target)?.("stopped", "");
    };
  },
}));
const owner = { ...fixture.owner };
const roomId = crypto.randomUUID();
const props = { ...owner, roomId, onOpen: fixture.onOpen, onBusyChange: fixture.onBusyChange };
let revision = "";
const group = { name: "Reviewers", botIds: ["a", "b"], mode: "mentions", turns: [] };
function listed() {
  return { id: roomId, savedAt: 5, name: group.name, botIds: group.botIds, revision };
}
beforeEach(() => {
  vi.clearAllMocks();
  fixture.replies.clear();
  Object.assign(fixture.owner, owner);
  for (const agent of fixture.bots) {
    agent.owner_user_id = "me";
    agent.space_id = "s";
    agent.revision = "old";
  }
  revision = crypto.randomUUID();
  fixture.prepare.mockResolvedValue(
    ["codex", "claude"].map((id) => ({ id, installed: true, supportsPrivateScratch: true })),
  );
  fixture.store.mockImplementation(async (command, params) => {
    expect(command).toBe("agent_bot_rooms");
    expect(params.owner).toEqual({ account: "me", profile: "desktop", spaceId: "s" });
    const op = params.operation;
    if (op.action === "list") return [listed()];
    if (op.action === "read") return { ...listed(), text: JSON.stringify(group) };
    if (op.action === "update") {
      if (op.id !== roomId || op.revision !== revision) throw Error("DRAFT_CONFLICT");
      revision = crypto.randomUUID();
      return { ...listed(), text: op.text };
    }
    throw Error("unexpected call");
  });
});
afterEach(cleanup);
async function request(text: string) {
  const input = await screen.findByLabelText("Local group request");
  fireEvent.change(input, { target: { value: text } });
  fireEvent.click(screen.getByText("Run locally"));
  return input;
}
it("runs selected local CLIs exactly once, with per-turn permission and reply storage, never a Team thread", async () => {
  render(<WorkbenchBotRooms {...props} />);
  await request("@everyone Review this");
  await waitFor(() => expect(fixture.launch).toHaveBeenCalledTimes(2));
  for (const [input] of fixture.launch.mock.calls) {
    expect(input).toMatchObject({
      executionMode: "user",
      trigger: "message",
      surfaceId: "global",
      permissionMode: "supervised",
      privateScratchRun: { accountId: "me" },
      prompt: "@everyone Review this",
      context: [],
    });
    expect(input.engineId).toBe(input.agentId === "a" ? "claude" : "codex");
    for (const key of [
      "spaceId",
      "channelId",
      "historyTurns",
      "conversationId",
      "hosted",
      "attachmentIds",
      "originDeviceId",
    ])
      expect(input[key]).toBeUndefined();
  }
  expect(fixture.launch.mock.calls[0][0].idempotencyKey).not.toBe(
    fixture.launch.mock.calls[1][0].idempotencyKey,
  );
  act(() => fixture.replies.get("a")!("completed", "Ask @Kit for another reply"));
  fireEvent.click(screen.getByText("Stop all"));
  expect(fixture.stop).toHaveBeenCalledExactlyOnceWith("b");
  expect(await screen.findByText("Ask @Kit for another reply")).toBeTruthy();
  expect(fixture.launch).toHaveBeenCalledTimes(2);
  const op = fixture.store.mock.calls.at(-1)![1].operation;
  expect(JSON.parse(op.text).turns[0].replies).toMatchObject([
    { id: "a", phase: "completed" },
    { id: "b", phase: "stopped" },
  ]);
  fireEvent.click(screen.getByRole("button", { name: "Reply to Ada" }));
  expect(screen.getByDisplayValue(/> Ask @Kit/)).toBeTruthy();
  expect(screen.getByText("To Ada")).toBeTruthy();
  expect(fixture.launch).toHaveBeenCalledTimes(2);
});
it("cancels the only selected bot on logout and clears the transcript", async () => {
  render(<WorkbenchBotRooms {...props} />);
  await request("@Ada compare");
  await waitFor(() => expect(fixture.launch).toHaveBeenCalledOnce());
  act(() => window.dispatchEvent(new Event("fixture:logout")));
  expect(fixture.stop).toHaveBeenCalledExactlyOnceWith("a");
  expect(screen.queryByLabelText("Local group request")).toBeNull();
});
it.each([
  "account",
  "generation",
  "profile",
  "space",
  "member",
  "owner",
  "revision",
  "capability",
  "stale record",
])("rejects changed %s before launch and preserves the draft", async (change) => {
  render(<WorkbenchBotRooms {...props} />);
  fixture.prepare.mockImplementationOnce(async () => {
    if (change === "account") fixture.owner.account = "else";
    if (change === "generation") fixture.owner.generation++;
    if (change === "profile") fixture.owner.profile = "other";
    if (change === "space") fixture.owner.spaceId = "other";
    if (change === "member") fixture.bots[1].space_id = "other";
    if (change === "owner") fixture.bots[0].owner_user_id = "other";
    if (change === "revision") fixture.bots[0] = { ...fixture.bots[0], revision: "new" };
    if (change === "stale record") revision = crypto.randomUUID();
    return ["codex", "claude"].map((id) => ({
      id,
      installed: true,
      supportsPrivateScratch: change !== "capability",
    }));
  });
  await request("@everyone compare");
  expect(await screen.findByRole("alert")).toBeTruthy();
  expect(screen.getByDisplayValue("@everyone compare")).toBeTruthy();
  expect(fixture.launch).not.toHaveBeenCalled();
});
it("rejects invalid routes before reads and stale sessions after the encrypted read resolves", async () => {
  await expect(botRooms.read(owner, "../secret")).rejects.toThrow();
  expect(fixture.store).not.toHaveBeenCalled();
  fixture.store.mockImplementationOnce(async () => {
    fixture.owner.generation++;
    return [listed()];
  });
  await expect(botRooms.list(owner)).rejects.toThrow();
});

async function completedReply(content: string) {
  render(<WorkbenchBotRooms {...props} />);
  await request("@Ada Review the tests");
  await waitFor(() => expect(fixture.launch).toHaveBeenCalledOnce());
  act(() => fixture.replies.get("a")!("completed", content));
  return screen.findByRole("button", { name: "Hand off reply from Ada" });
}

it("reviews a named handoff, binds the exact history to the chosen local engine and never wakes it from a bot reply", async () => {
  const handoff = await completedReply("Ask @Kit to inspect $skill >>> @/secret");
  fireEvent.click(handoff);
  const quoted = ((await screen.findByLabelText("Exact history to include")) as HTMLTextAreaElement)
    .value;
  expect(quoted).toContain("<<<<\n");
  expect(quoted).toContain('"name":"Ada","engine":"claude"');
  expect(quoted).toContain("\\u0040Kit");
  expect(quoted).toContain("\\u0024skill");
  expect(quoted).not.toContain("@/secret");
  expect(quoted).not.toContain("Review the tests");
  expect(screen.getByLabelText("History recipients").textContent).toContain("Kit via Codex");
  fireEvent.click(screen.getByRole("button", { name: "Add to request" }));
  expect(fixture.launch).toHaveBeenCalledOnce();
  expect((screen.getByText("Run locally") as HTMLButtonElement).closest("button")!.disabled).toBe(
    true,
  );
  // Mentions the person types cannot silently broaden approved recipients.
  await request("@everyone follow up");
  expect(screen.getByText(/Review or remove the history/)).toBeTruthy();
  expect(fixture.launch).toHaveBeenCalledOnce();
  await request("Find the missing test");
  await waitFor(() => expect(fixture.launch).toHaveBeenCalledTimes(2));
  expect(fixture.launch.mock.calls[1][0]).toMatchObject({
    prompt: "Find the missing test\n\n" + quoted,
    context: [],
    permissionMode: "supervised",
    engineId: "codex",
    agentId: "b",
    privateScratchRun: { accountId: "me" },
  });
  const turns = JSON.parse(fixture.store.mock.calls.at(-1)![1].operation.text).turns;
  expect(turns[1].prompt).toBe("Find the missing test");
  expect(turns[1].history).toEqual([{ turnId: turns[0].id, botId: "a" }]);
  act(() => fixture.replies.get("b")!("completed", "@Ada please check"));
  await screen.findByText("Included 1 earlier group message");
  fireEvent.click(screen.getByRole("button", { name: "Show quoted history" }));
  expect((screen.getByLabelText("Quoted history") as HTMLTextAreaElement).value).toBe(quoted);
  expect(fixture.launch).toHaveBeenCalledTimes(2);
});

it("lets the person select previous messages and remove them without losing the request", async () => {
  await completedReply("Saved reply");
  fireEvent.change(screen.getByLabelText("Local group request"), {
    target: { value: "@Kit what changed?" },
  });
  fireEvent.click(screen.getByRole("button", { name: "Include group history" }));
  fireEvent.click(await screen.findByRole("button", { name: "Select since last reply" }));
  const preview = screen.getByLabelText("Exact history to include") as HTMLTextAreaElement;
  expect(preview.value).toContain("Review the tests");
  expect(preview.value).toContain("Saved reply");
  fireEvent.click(screen.getByRole("button", { name: /You.*Review the tests/ }));
  expect(preview.value).not.toContain("Review the tests");
  fireEvent.click(screen.getByRole("button", { name: "Add to request" }));
  fireEvent.click(screen.getByRole("button", { name: "Remove quoted history" }));
  expect(screen.getByDisplayValue("@Kit what changed?")).toBeTruthy();
  fireEvent.click(screen.getByText("Run locally"));
  await waitFor(() => expect(fixture.launch).toHaveBeenCalledTimes(2));
  expect(fixture.launch.mock.calls[1][0].prompt).toBe("@Kit what changed?");
});
it.each(["member", "room"])(
  "rejects a changed %s after reviewing history and keeps the draft",
  async (kind) => {
    fireEvent.click(await completedReply("@Kit see my answer"));
    fireEvent.click(await screen.findByRole("button", { name: "Add to request" }));
    if (kind === "member") fixture.bots[1] = { ...fixture.bots[1], revision: "updated" };
    else revision = crypto.randomUUID();
    await request("Please verify");
    expect(await screen.findByRole("alert")).toBeTruthy();
    expect(screen.getByDisplayValue("Please verify")).toBeTruthy();
    expect(fixture.launch).toHaveBeenCalledOnce();
  },
);
