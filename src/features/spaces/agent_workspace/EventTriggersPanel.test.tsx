import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { deferred } from "@/tests/deferred";
import { WorkbenchAutomationsPage } from "./WorkbenchAutomationsPage";
import { triggerSession } from "./event_triggers";

const world = vi.hoisted(() => ({
  api: vi.fn(),
  copy: vi.fn(),
  account: "ana",
  generation: 1,
  base: "https://misty.test/v1",
  device: { id: "mac", remote_control: true, name: "Studio", online: true },
}));
vi.mock("@/features/account", () => ({
  useAuth: () => ({ user: { id: world.account } }),
  useHostsStore: Object.assign(
    (read: (s: unknown) => unknown) => read({ devices: [world.device], loaded: true }),
    { getState: () => ({ load: async () => {} }) },
  ),
  computerDevicesOf: () => [world.device],
  activeHostOf: () => world.device,
}));
vi.mock("@/api/client/session", () => ({
  apiSessionInvalidEvent: "test:expired",
  isAPISessionTransitioning: () => false,
  readAPIAccountId: () => world.account,
  readAPISessionGeneration: () => world.generation,
}));
vi.mock("@/api/deployment/server_choice", () => ({ currentAPIBase: () => world.base }));
vi.mock("@/features/app-windows", () => ({
  currentProfile: () => ({ id: "profile" }),
  spaceWindow: () => ({ spaceId: "design" }),
}));
vi.mock("@/features/spaces/list/use_spaces_store", () => ({ useSpacesStore: () => true }));
vi.mock("@/features/agents", () => ({ agentThreadPath: vi.fn() }));
vi.mock("@/features/spaces/api/api", () => ({ spaceRequest: world.api }));
vi.mock("@/features/spaces/chat/space_conversations_resource", () => ({
  useSpaceConversationList: () => {
    const allowed = {
      id: "only",
      space_id: "design",
      audience: "single",
      title: "Review agent",
      kind: "agent",
      agent_id: "bot",
      readable: true,
      permissions: ["messages.write"],
    };
    return {
      data: [
        allowed,
        { ...allowed, id: "other", space_id: "team" },
        { ...allowed, id: "human", kind: "text" },
        { ...allowed, id: "group", audience: "space" },
      ],
    };
  },
}));
const row = {
  id: "wh_123",
  space_id: "design",
  created_by: "ana",
  channel_id: "only",
  target_device_id: "mac",
  name: "Checks",
  prompt_template: "Check {{body.id}}",
  event_types: ["push"],
  enabled: false,
  config_version: "12345678-abcd-1234-5678-123456789012",
};
const key = "b".repeat(64);
const address = "/spaces/design/event-triggers";
const button = (name: string) => screen.getByRole("button", { name });
const clipboard = Object.getOwnPropertyDescriptor(navigator, "clipboard");
const scroll = Object.getOwnPropertyDescriptor(HTMLElement.prototype, "scrollIntoView");
afterEach(() => {
  cleanup();
  if (clipboard) Object.defineProperty(navigator, "clipboard", clipboard);
  else Reflect.deleteProperty(navigator, "clipboard");
  if (scroll) Object.defineProperty(HTMLElement.prototype, "scrollIntoView", scroll);
  else Reflect.deleteProperty(HTMLElement.prototype, "scrollIntoView");
  world.api.mockReset();
  world.copy.mockReset();
  world.account = "ana";
  world.base = "https://misty.test/v1";
});
it("reviews a paused event on a private computer, copies the endpoint and key only on request", async () => {
  Object.defineProperty(navigator, "clipboard", {
    configurable: true,
    value: { writeText: world.copy },
  });
  HTMLElement.prototype.scrollIntoView = vi.fn();
  world.api
    .mockResolvedValueOnce({ triggers: [] })
    .mockResolvedValueOnce({ ...row, signing_key: key });
  render(<WorkbenchAutomationsPage spaceId="design" mode="events" />);
  await waitFor(() => expect((button("New webhook") as HTMLButtonElement).disabled).toBe(false));
  expect(world.api.mock.calls[0][0]).toBe(address);
  fireEvent.click(button("New webhook"));
  const fill = (name: string, value: string) =>
    fireEvent.change(screen.getByLabelText(name), { target: { value } });
  fill("Name", "Checks");
  for (const [name, label] of [
    ["Private agent chat", "Review agent"],
    ["Computer", "Studio"],
  ]) {
    fireEvent.keyDown(screen.getByLabelText(name), { key: "Enter" });
    const option = await screen.findByRole("option", { name: label });
    expect(screen.getAllByRole("option")).toHaveLength(1);
    fireEvent.click(option);
  }
  fill("Prompt", "Check {{body.id}}");
  fireEvent.click(button("Review webhook"));
  expect(world.api).toHaveBeenCalledTimes(1);
  fireEvent.click(button("Create webhook"));
  await screen.findByText("Save your signing key");
  expect(world.api.mock.calls[1][0]).toBe(address);
  const request = world.api.mock.calls[1][1];
  expect(request).toMatchObject({ method: "POST", cache: "no-store" });
  expect(JSON.parse(request.body)).toMatchObject({
    channel_id: "only",
    target_device_id: "mac",
    enabled: false,
    event_types: ["push"],
    filters: [],
  });
  expect(document.body.innerHTML).not.toContain(key);
  expect(world.copy).not.toHaveBeenCalled();
  fireEvent.click(button("Copy webhook URL"));
  await waitFor(() =>
    expect(world.copy).toHaveBeenCalledWith("https://misty.test/v1/webhooks/wh_123"),
  );
  await waitFor(() =>
    expect((button("Copy signing key") as HTMLButtonElement).disabled).toBe(false),
  );
  fireEvent.click(button("Copy signing key"));
  await waitFor(() => expect(screen.queryByText("Save your signing key")).toBeNull());
  expect(world.copy).toHaveBeenLastCalledWith(key);
  expect(world.api).toHaveBeenCalledTimes(2);
});
it("checks account and Space for every row and guards edits against stale configuration", async () => {
  const session = triggerSession("ana", "design");
  world.api
    .mockResolvedValueOnce({ triggers: [{ ...row, space_id: "other" }] })
    .mockResolvedValueOnce({ triggers: [{ ...row, created_by: "other" }] })
    .mockResolvedValueOnce({ triggers: [row] });
  await expect(session.list()).rejects.toThrow();
  await expect(session.list()).rejects.toThrow();
  const [item] = await session.list();
  world.api.mockResolvedValueOnce(row);
  await expect(session.save(item.row, item)).rejects.toThrow();
  expect(world.api).toHaveBeenLastCalledWith(
    address + "/wh_123",
    expect.objectContaining({
      method: "PATCH",
      headers: { "If-Match": '"' + row.config_version + '"' },
    }),
  );
  world.base = "https://other.test/v1";
  await expect(session.remove(item)).rejects.toThrow();
  expect(world.api).toHaveBeenCalledTimes(4);
});
it("drops pending credentials on scope change, sign out and close", async () => {
  const pending = deferred<unknown>();
  world.api.mockResolvedValueOnce({ triggers: [row] }).mockReturnValueOnce(pending.promise);
  const session = triggerSession("ana", "design");
  const [prior] = await session.list();
  const next = session.save(prior.row, prior, true);
  world.generation++;
  pending.resolve({
    ...row,
    config_version: "32345678-abcd-1234-5678-123456789012",
    signing_key: key,
  });
  await expect(next).rejects.toThrow();
  session.close();
  await expect(session.copy(prior, true)).rejects.toThrow();
  expect(world.copy).not.toHaveBeenCalled();
});
