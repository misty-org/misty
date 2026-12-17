import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { AiInvocationRequest } from "@/features/agents/runs/invocations/invocation_types";
import { acceptsPrivateCheck } from "@/features/agents/runs/invocations/private_check_scope";
import type { AgentProfile } from "@/shared/schemas";
import type { AgentThreadRow } from "./thread_types";
import { PrivateSecretCheck } from "./PrivateSecretCheck";

const fixture = vi.hoisted(() => ({
  owner: { account: "me", profile: "p", spaceId: "s", generation: 1 },
  run: "r",
  invoke: vi.fn(),
  verify: vi.fn(),
  event: (_: { payload: string }) => {},
  unlisten: vi.fn(),
}));
vi.mock("@/native/invoke", () => ({ invoke: fixture.invoke }));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => true }));
vi.mock("@/shared/platform/mobile", () => ({ isMobileApp: () => false }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({
    listen: async (event: string, cb: typeof fixture.event) => {
      expect(event).toBe("misty://private-secret-check");
      fixture.event = cb;
      return fixture.unlisten;
    },
  }),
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
vi.mock("./thread_runner", () => ({ runningRunId: () => fixture.run }));
vi.mock("./thread_body", () => ({}));
vi.mock("@/features/agents/conversations/ask/local_agent_draft", () => ({
  verifyLocalAgentTarget: fixture.verify,
}));
const id = "1a0a70d2-e926-431d-84dd-ef4bbaa010df";
const proof = "9a32720d-edd3-4cde-9ca3-43c656d78f44";
const place = { spaceId: "s", channelId: "ch", threadId: "th", agentId: "a", projectId: "project" };
const target = {
  spaceId: "s",
  channelId: "ch",
  threadId: "th",
  agentId: "a",
  account: "me",
  profile: "p",
};
const agent = {
  id: "a",
  name: "Ada",
  space_id: "s",
  enabled: true,
  system_managed: false,
  owner_user_id: "me",
} as AgentProfile;
const thread = {
  id: "th",
  space_id: "s",
  conversation_id: "ch",
  maker_user_id: "me",
  members: ["me"],
} as AgentThreadRow;
const props = { place, account: "me", agent, thread };
const input = {
  agentId: "a",
  spaceId: "s",
  channelId: "ch",
  windowLabel: "win",
  conversationId: "th",
  trigger: "message",
  executionMode: "user",
  originDeviceId: "this-device",
} as AiInvocationRequest;
const read = { action: "read" };
const reference = "op://Private/Example/credential";
const card = () => screen.queryByRole("group", { name: "Private availability check" });
const button = (name: string) => screen.getByRole("button", { name });
function expectIPC(operation: object) {
  expect(fixture.invoke).toHaveBeenLastCalledWith("onepassword_review", {
    runId: "r",
    target,
    operation,
  });
}
beforeEach(() => {
  vi.resetAllMocks();
  fixture.run = "r";
  fixture.owner = { account: "me", profile: "p", spaceId: "s", generation: 1 };
  fixture.invoke.mockImplementation(async (_command: string, { operation }) => {
    if (operation.action === "read") return { id, label: "API_KEY" };
    if (operation.action === "check") return { status: "ready", proof };
    return null;
  });
  fixture.verify.mockResolvedValue({ ctx: { account: "me", guard: vi.fn() }, agent });
});
afterEach(cleanup);

async function startCheck() {
  render(<PrivateSecretCheck {...props} />);
  fireEvent.click(await screen.findByRole("button", { name: "Review privately" }));
  expectIPC(read);
  expect(fixture.verify).not.toHaveBeenCalled();
  fireEvent.change(screen.getByLabelText("1Password reference"), { target: { value: reference } });
  fireEvent.click(button("Check reference"));
}
it("offers checks before a local run starts, only while the specific private thread is visible", async () => {
  fixture.run = "";
  const view = render(<PrivateSecretCheck {...props} />);
  expect(acceptsPrivateCheck("me", input)).toBe(true);
  expect(acceptsPrivateCheck("them", input)).toBe(false);
  for (const change of [
    { agentId: "other" },
    { conversationId: "other" },
    { spaceId: "other" },
    { channelId: "other" },
    { taskId: "other" },
    { hosted: true },
    { originDeviceId: undefined },
    { parentRunId: "other" },
    { computerUse: true },
  ]) {
    expect(acceptsPrivateCheck("me", { ...input, ...change })).toBe(false);
  }
  await act(async () => {
    fixture.event({ payload: "unrelated" });
  });
  expect(fixture.invoke).not.toHaveBeenCalled();
  fixture.run = "r";
  await act(async () => {
    fixture.event({ payload: "r" });
  });
  expect(card()).toBeTruthy();
  view.rerender(<PrivateSecretCheck {...props} thread={{ ...thread, members: ["me", "guest"] }} />);
  expect(card()).toBeNull();
  expect(acceptsPrivateCheck("me", input)).toBe(false);
  await waitFor(() => expect(fixture.unlisten).toHaveBeenCalledTimes(1));
});
it("skips foreign, imported, shared and mismatched threads before any IPC", async () => {
  for (const changes of [
    { account: "another" },
    { place: { ...place, threadId: "other" } },
    { thread: { ...thread, imported: true } },
    { thread: { ...thread, lease_user_id: "other" } },
    { thread: { ...thread, run_sender_user_id: "other" } },
    { thread: { ...thread, maker_user_id: "other" } },
    { thread: { ...thread, members: ["other"] } },
    { agent: { ...agent, owner_user_id: "other" } },
    { agent: { ...agent, system_managed: true } },
  ]) {
    render(<PrivateSecretCheck {...props} {...changes} />);
  }
  await act(async () => {});
  expect(acceptsPrivateCheck("me", input)).toBe(false);
  expect(fixture.invoke).not.toHaveBeenCalled();
});
it("privately checks a reference, then revalidates access and confirms only availability", async () => {
  await startCheck();
  await screen.findByText("1Password confirmed access to this reference.");
  expectIPC({ action: "check", id, reference });
  expect(fixture.invoke).toHaveBeenCalledTimes(2);
  expect(document.body.textContent).not.toContain(proof);
  expect(fixture.verify).toHaveBeenCalledExactlyOnceWith(place);
  fireEvent.click(button("Share availability only"));
  await waitFor(() => expect(card()).toBeNull());
  expectIPC({ action: "confirm", id, proof });
  expect(fixture.verify).toHaveBeenCalledTimes(2);
  expect(fixture.invoke).toHaveBeenCalledTimes(3);
});
it("declines without opening a vault, reading references or consulting the Space", async () => {
  render(<PrivateSecretCheck {...props} />);
  fireEvent.click(await screen.findByRole("button", { name: "Decline" }));
  await waitFor(() => expect(card()).toBeNull());
  expectIPC({ action: "decline", id });
  expect(fixture.invoke).toHaveBeenCalledTimes(2);
  expect(fixture.verify).not.toHaveBeenCalled();
});
it("cannot share a successful check if access changed and never displays API errors", async () => {
  await startCheck();
  await screen.findByText("1Password confirmed access to this reference.");
  fixture.verify.mockRejectedValueOnce(Error("sensitive transport trace"));
  fireEvent.click(button("Share availability only"));
  await screen.findByText(/Couldn’t confirm this request/);
  expect(document.body.textContent).not.toContain("sensitive transport trace");
  expect(fixture.invoke).toHaveBeenCalledTimes(2);
  expect((button("Share availability only") as HTMLButtonElement).disabled).toBe(true);
});
it("clears the card on logout and discards delayed reads or confirmations", async () => {
  let finish: (v: unknown) => void = () => {};
  fixture.verify.mockReturnValueOnce(
    new Promise((resolve) => {
      finish = resolve;
    }),
  );
  await startCheck();
  await waitFor(() => expect(fixture.verify).toHaveBeenCalledTimes(1));
  await act(async () => {
    fixture.owner.generation++;
    window.dispatchEvent(new Event("fixture:logout"));
    finish({ ctx: { account: "me", guard: vi.fn() }, agent });
  });
  expect(card()).toBeNull();
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(acceptsPrivateCheck("me", input)).toBe(false);
  expect(fixture.invoke).toHaveBeenCalledTimes(1);
});
it("never echoes unsolicited input or keeps stale requests after expiry", async () => {
  fixture.invoke.mockResolvedValueOnce({ id, label: "foreign payload" });
  render(<PrivateSecretCheck {...props} />);
  await waitFor(() => expect(fixture.invoke).toHaveBeenCalledTimes(1));
  expect(card()).toBeNull();
  expect(document.body.textContent).not.toContain("foreign payload");
  await act(async () => {
    fixture.event({ payload: "r" });
  });
  expect(card()).toBeTruthy();
  fixture.invoke.mockResolvedValueOnce(null);
  await act(async () => {
    fixture.event({ payload: "r" });
  });
  expect(card()).toBeNull();
});

it("binds an account only inside the local check and shares only proof on confirmation", async () => {
  render(<PrivateSecretCheck {...props} />);
  fireEvent.click(await screen.findByRole("button", { name: "Review privately" }));
  fireEvent.change(screen.getByLabelText("1Password account"), { target: { value: "work" } });
  fireEvent.change(screen.getByLabelText("1Password reference"), { target: { value: reference } });
  fireEvent.click(button("Check reference"));
  await screen.findByText("1Password confirmed access to this reference.");
  expectIPC({ action: "check", id, reference: { reference, account: "work" } });
  fireEvent.click(button("Share availability only"));
  await waitFor(() => expect(card()).toBeNull());
  expectIPC({ action: "confirm", id, proof });
});
